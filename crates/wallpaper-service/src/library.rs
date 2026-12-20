//! Library import pipeline, availability and posters (spec `wallpaper-library`, handover §4.5).
//!
//! The import runs on a blocking worker. It copies the referenced regular files of the source
//! into a private staging directory through descriptor-relative, no-follow opens, closes the
//! source handles, and validates the staged bytes with the scene core. Only the core commits.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::Instant;

use ipc_contract::{Availability, ErrorCode, ImportKind};
use scene_core::diag::Diagnostic;
use scene_core::fsx::{OpenError, SceneDir};
use scene_core::manifest::LayerType;
use scene_core::standalone::standalone_manifest;
use scene_core::validate::{
    MANIFEST_FILE, MAX_PACKAGE_BYTES, ValidatedScene, validate_manifest_bytes, validate_scene,
};
use scene_core::{RenderTarget, SceneRenderer, SceneTime};

use crate::state::{Entry, FileRec, NativeStill};
use crate::util;

/// Import stage, as seen by job polling.
pub mod stage {
    /// Accepted, not yet staging.
    pub const QUEUED: u8 = 0;
    /// Copying into staging.
    pub const STAGING: u8 = 1;
    /// Validating staged bytes.
    pub const VALIDATING: u8 = 2;
    /// Handed to the core for commit.
    pub const COMMITTING: u8 = 3;
}

/// Shared progress of the one running import.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes copied.
    pub completed: AtomicU64,
    /// Total bytes; 0 while unknown.
    pub total: AtomicU64,
    /// See [`stage`].
    pub stage: AtomicU8,
    /// Cancellation request.
    pub cancel: AtomicBool,
}

/// Why an import failed. Carries no path or manifest text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportFail {
    /// Contract error code.
    pub code: ErrorCode,
    /// Field path inside the manifest, when the scene core named one.
    pub field: Option<String>,
}

impl ImportFail {
    fn code(code: ErrorCode) -> Self {
        Self { code, field: None }
    }
}

impl From<&Diagnostic> for ImportFail {
    fn from(d: &Diagnostic) -> Self {
        let field = d.field_path.to_string();
        Self {
            code: ErrorCode::parse(d.code.as_str()).unwrap_or(ErrorCode::InvalidManifest),
            field: (!field.is_empty()).then_some(field),
        }
    }
}

fn first(diags: &[Diagnostic]) -> ImportFail {
    diags.first().map_or(
        ImportFail::code(ErrorCode::InvalidManifest),
        ImportFail::from,
    )
}

fn open_fail(e: OpenError) -> ImportFail {
    ImportFail::code(match e {
        OpenError::Missing => ErrorCode::MissingAsset,
        OpenError::NotRegular => ErrorCode::InvalidPath,
        OpenError::TooLarge => ErrorCode::ResourceLimit,
        OpenError::Unreadable => ErrorCode::IoFailure,
    })
}

fn io_fail(e: &std::io::Error) -> ImportFail {
    ImportFail::code(match e.kind() {
        std::io::ErrorKind::NotFound => ErrorCode::NotFound,
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
            ErrorCode::ResourceLimit
        }
        _ => ErrorCode::IoFailure,
    })
}

/// A validated, staged import awaiting commit.
#[derive(Debug)]
pub struct Staged {
    /// Staging directory, to be renamed into the library.
    pub dir: PathBuf,
    /// Entry without its ID.
    pub entry: Entry,
}

struct Guard<'a> {
    progress: &'a Progress,
    deadline: Instant,
}

impl Guard<'_> {
    fn check(&self) -> Result<(), ImportFail> {
        if self.progress.cancel.load(Ordering::SeqCst) {
            return Err(ImportFail::code(ErrorCode::Cancelled));
        }
        if Instant::now() > self.deadline {
            return Err(ImportFail::code(ErrorCode::Timeout));
        }
        Ok(())
    }
}

/// Stages and validates one import. On failure the staging directory is removed.
///
/// # Errors
/// [`ImportFail`] with the contract code; `Cancelled` and `Timeout` included.
pub fn stage_import(
    kind: ImportKind,
    source: &Path,
    staging: &Path,
    progress: &Progress,
    deadline: Instant,
) -> Result<Staged, ImportFail> {
    let result = stage_inner(kind, source, staging, &Guard { progress, deadline });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(staging);
    }
    result
}

fn stage_inner(
    kind: ImportKind,
    source: &Path,
    staging: &Path,
    guard: &Guard<'_>,
) -> Result<Staged, ImportFail> {
    guard.check()?;
    util::private_dir(staging).map_err(|e| io_fail(&e))?;
    guard.progress.stage.store(stage::STAGING, Ordering::SeqCst);
    match kind {
        ImportKind::File => stage_file(source, staging, guard)?,
        ImportKind::Folder => stage_folder(source, staging, guard)?,
    }
    util::sync_dir(staging).map_err(|e| io_fail(&e))?;
    guard.check()?;
    guard
        .progress
        .stage
        .store(stage::VALIDATING, Ordering::SeqCst);
    let dir = SceneDir::open(staging).map_err(|e| io_fail(&e))?;
    let validated = validate_scene(&dir).map_err(|d| first(&d))?;
    guard.check()?;
    let entry = entry_for(staging, &validated).map_err(|e| io_fail(&e))?;
    Ok(Staged {
        dir: staging.to_owned(),
        entry,
    })
}

fn stage_file(source: &Path, staging: &Path, guard: &Guard<'_>) -> Result<(), ImportFail> {
    let (Some(parent), Some(name)) = (source.parent(), source.file_name()) else {
        return Err(ImportFail::code(ErrorCode::InvalidPath));
    };
    let name_str = name
        .to_str()
        .ok_or(ImportFail::code(ErrorCode::InvalidPath))?;
    let dir = SceneDir::open(parent).map_err(|e| io_fail(&e))?;
    let file = dir.open_regular(name_str).map_err(open_fail)?;
    if file.size() > MAX_PACKAGE_BYTES {
        return Err(ImportFail::code(ErrorCode::ResourceLimit));
    }
    guard.progress.total.store(file.size(), Ordering::SeqCst);
    let bytes = file.read_all().map_err(open_fail)?;
    drop(dir);
    guard
        .progress
        .completed
        .store(bytes.len() as u64, Ordering::SeqCst);
    guard.check()?;
    let scene =
        standalone_manifest(OsStr::new(name_str), &bytes).map_err(|d| ImportFail::from(&d))?;
    let manifest = serde_json::to_vec_pretty(&scene.manifest)
        .map_err(|_| ImportFail::code(ErrorCode::IoFailure))?;
    util::write_new_synced(&staging.join(scene.asset_file), &bytes).map_err(|e| io_fail(&e))?;
    util::write_new_synced(&staging.join(MANIFEST_FILE), &manifest).map_err(|e| io_fail(&e))?;
    Ok(())
}

fn stage_folder(source: &Path, staging: &Path, guard: &Guard<'_>) -> Result<(), ImportFail> {
    let dir = SceneDir::open(source).map_err(|e| io_fail(&e))?;
    let manifest_file = dir.open_regular(MANIFEST_FILE).map_err(open_fail)?;
    if manifest_file.size() > scene_core::json::MAX_MANIFEST_BYTES as u64 {
        return Err(ImportFail::code(ErrorCode::ResourceLimit));
    }
    let manifest_bytes = manifest_file.read_all().map_err(open_fail)?;
    let manifest = validate_manifest_bytes(&manifest_bytes).map_err(|d| first(&d))?;
    let mut files: Vec<&str> = manifest.layers.iter().map(|l| l.file.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let mut opened = Vec::with_capacity(files.len());
    let mut total = manifest_bytes.len() as u64;
    for f in &files {
        let handle = dir.open_regular(f).map_err(open_fail)?;
        total = total.saturating_add(handle.size());
        if total > MAX_PACKAGE_BYTES {
            return Err(ImportFail::code(ErrorCode::ResourceLimit));
        }
        opened.push((*f, handle));
    }
    guard.progress.total.store(total, Ordering::SeqCst);
    util::write_new_synced(&staging.join(MANIFEST_FILE), &manifest_bytes)
        .map_err(|e| io_fail(&e))?;
    let mut done = manifest_bytes.len() as u64;
    let mut created: Vec<PathBuf> = Vec::new();
    guard.progress.completed.store(done, Ordering::SeqCst);
    for (relative, handle) in opened {
        guard.check()?;
        let bytes = handle.read_all().map_err(open_fail)?;
        let target = staging.join(relative);
        if let Some(parent) = target.parent()
            && parent != staging
        {
            util::private_dir(parent).map_err(|e| io_fail(&e))?;
            // Every nested directory up to staging is flushed before commit.
            for dir in parent.ancestors().take_while(|d| *d != staging) {
                if !created.iter().any(|c| c == dir) {
                    created.push(dir.to_owned());
                }
            }
        }
        util::write_new_synced(&target, &bytes).map_err(|e| io_fail(&e))?;
        done += bytes.len() as u64;
        guard.progress.completed.store(done, Ordering::SeqCst);
    }
    // Deepest first, so each directory's own entry is durable in its parent.
    created.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in &created {
        util::sync_dir(d).map_err(|e| io_fail(&e))?;
    }
    // Source handles are closed here; validation reads only the staged copy.
    drop(dir);
    Ok(())
}

fn entry_for(dir: &Path, v: &ValidatedScene) -> std::io::Result<Entry> {
    let mut files = vec![FileRec {
        path: MANIFEST_FILE.into(),
        size: std::fs::symlink_metadata(dir.join(MANIFEST_FILE))?.len(),
    }];
    for f in &v.files {
        if f != MANIFEST_FILE && !files.iter().any(|r| r.path == *f) {
            files.push(FileRec {
                path: f.clone(),
                size: std::fs::symlink_metadata(dir.join(f))?.len(),
            });
        }
    }
    let m = &v.manifest;
    let mut asset_types: Vec<String> = Vec::new();
    for l in &m.layers {
        let t = layer_type_name(l.kind).to_owned();
        if !asset_types.contains(&t) {
            asset_types.push(t);
        }
    }
    let native_still = match &m.layers[..] {
        [only] if only.kind == LayerType::Image && only.cycles.is_none() => Some(NativeStill {
            file: only.file.clone(),
            background: m.canvas.background_rgb(),
        }),
        _ => None,
    };
    Ok(Entry {
        id: String::new(),
        title: m.title.clone(),
        author: m.author.clone(),
        license: m.license.clone(),
        source: m.source.clone(),
        asset_types,
        encoded_bytes: files.iter().map(|f| f.size).sum(),
        files,
        native_still,
    })
}

fn layer_type_name(t: LayerType) -> &'static str {
    match t {
        LayerType::Image => "image",
        LayerType::Indexed => "indexed",
        LayerType::Apng => "apng",
    }
}

/// Moves a staged import into the library under `id` and syncs the library directory.
///
/// # Errors
/// I/O failure; the staging directory stays for startup cleanup.
pub fn commit_dir(staged: &Path, library: &Path, id: &str) -> std::io::Result<PathBuf> {
    let target = library.join(id);
    std::fs::rename(staged, &target)?;
    util::sync_dir(library)?;
    Ok(target)
}

/// Cheap availability check: every recorded file is a regular file of the recorded size.
#[must_use]
pub fn availability(library: &Path, entry: &Entry) -> Availability {
    let dir = library.join(&entry.id);
    for f in &entry.files {
        match std::fs::symlink_metadata(dir.join(&f.path)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Availability::Missing,
            Err(_) => return Availability::ResourceUnavailable,
            Ok(m) if !m.file_type().is_file() || m.len() != f.size => return Availability::Invalid,
            Ok(_) => {}
        }
    }
    Availability::Available
}

/// An RGBA picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// RGBA bytes, row-major.
    pub rgba: Vec<u8>,
}

/// Loads the scene for rendering with the scene-core reference renderer, which re-validates the
/// managed files first.
///
/// # Errors
/// The first diagnostic when validation or preparation fails.
pub fn load_renderer(dir: &Path) -> Result<SceneRenderer, ImportFail> {
    let scene = SceneDir::open(dir).map_err(|e| io_fail(&e))?;
    SceneRenderer::load(&scene).map_err(|d| first(&d))
}

/// Whether the scene changes over time (palette cycles or APNG layers).
#[must_use]
pub fn is_animated(entry: &Entry) -> bool {
    entry.native_still.is_none()
        && entry
            .asset_types
            .iter()
            .any(|t| t == "indexed" || t == "apng")
}

/// Renders a frame fitted without distortion into `box_w` × `box_h`.
#[must_use]
pub fn render_fit(renderer: &mut SceneRenderer, t: SceneTime, box_w: u32, box_h: u32) -> Picture {
    let f = renderer.render(
        t,
        RenderTarget::Fit {
            width: box_w,
            height: box_h,
        },
    );
    Picture {
        width: f.width,
        height: f.height,
        rgba: f.rgba,
    }
}

/// The t = 0 poster fitted into `box_w` × `box_h`.
///
/// # Errors
/// The first diagnostic when validation or preparation fails.
pub fn render_poster(dir: &Path, box_w: u32, box_h: u32) -> Result<Picture, ImportFail> {
    let mut renderer = load_renderer(dir)?;
    Ok(render_fit(&mut renderer, SceneTime::ZERO, box_w, box_h))
}

#[cfg(test)]
pub mod fixtures {
    //! Concrete PNG fixtures built in memory.

    /// Encodes an RGB PNG of `w` × `h` filled with `rgb`.
    #[must_use]
    pub fn png_rgb(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut writer = enc.write_header().unwrap();
            let data: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
            writer.write_image_data(&data).unwrap();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!("pw-lib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }
    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(120)
    }

    #[test]
    fn single_png_import_stages_a_valid_still() {
        let t = tmp("png");
        std::fs::write(
            t.0.join("Sunset Sky.png"),
            fixtures::png_rgb(4, 2, [200, 10, 10]),
        )
        .unwrap();
        let p = Progress::default();
        let staged = stage_import(
            ImportKind::File,
            &t.0.join("Sunset Sky.png"),
            &t.0.join("stage"),
            &p,
            soon(),
        )
        .unwrap();
        assert_eq!(staged.entry.title, "Sunset Sky");
        assert_eq!(staged.entry.asset_types, vec!["image"]);
        assert_eq!(staged.entry.files[0].path, MANIFEST_FILE);
        assert!(staged.entry.native_still.is_some());
        assert_eq!(
            p.completed.load(Ordering::SeqCst),
            p.total.load(Ordering::SeqCst)
        );
        let lib = t.0.join("library");
        std::fs::create_dir(&lib).unwrap();
        let mut entry = staged.entry;
        entry.id = "11111111-1111-4111-8111-111111111111".into();
        commit_dir(&staged.dir, &lib, &entry.id).unwrap();
        assert_eq!(availability(&lib, &entry), Availability::Available);
        let poster = render_poster(&lib.join(&entry.id), 640, 360).unwrap();
        assert_eq!((poster.width, poster.height), (640, 320));
        assert_eq!(&poster.rgba[..4], &[200, 10, 10, 255]);
        std::fs::remove_file(lib.join(&entry.id).join("image.png")).unwrap();
        assert_eq!(availability(&lib, &entry), Availability::Missing);
    }

    #[test]
    fn symlinked_source_file_is_refused() {
        let t = tmp("link");
        std::fs::write(t.0.join("real.png"), fixtures::png_rgb(1, 1, [0, 0, 0])).unwrap();
        std::os::unix::fs::symlink(t.0.join("real.png"), t.0.join("link.png")).unwrap();
        let err = stage_import(
            ImportKind::File,
            &t.0.join("link.png"),
            &t.0.join("stage"),
            &Progress::default(),
            soon(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidPath);
        assert!(!t.0.join("stage").exists(), "staging removed on failure");
    }

    #[test]
    fn folder_with_invalid_manifest_reports_the_field() {
        let t = tmp("bad");
        let src = t.0.join("scene");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("scene.json"), br##"{"version":1,"title":"x","canvas":{"width":0,"height":1,"background":"#000000"},"layers":[]}"##).unwrap();
        let err = stage_import(
            ImportKind::Folder,
            &src,
            &t.0.join("stage"),
            &Progress::default(),
            soon(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidManifest);
        assert!(err.field.is_some());
    }

    #[test]
    fn source_swapped_after_copy_does_not_affect_the_staged_bytes() {
        let t = tmp("swap");
        let src = t.0.join("scene");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("a.png"), fixtures::png_rgb(2, 2, [0, 255, 0])).unwrap();
        std::fs::write(
            src.join("scene.json"),
            br##"{"version":1,"title":"Swap","canvas":{"width":2,"height":2,"background":"#000000","sampling":"linear"},"layers":[{"id":"a","type":"image","file":"a.png","x":0,"y":0,"opacity":1}]}"##,
        )
        .unwrap();
        let staged = stage_import(
            ImportKind::Folder,
            &src,
            &t.0.join("stage"),
            &Progress::default(),
            soon(),
        )
        .unwrap();
        std::fs::write(src.join("a.png"), b"not a png").unwrap();
        let poster = render_poster(&staged.dir, 2, 2).unwrap();
        assert_eq!(&poster.rgba[..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn cancel_and_deadline() {
        let t = tmp("cancel");
        std::fs::write(t.0.join("a.png"), fixtures::png_rgb(1, 1, [0, 0, 0])).unwrap();
        let p = Progress::default();
        p.cancel.store(true, Ordering::SeqCst);
        let err = stage_import(
            ImportKind::File,
            &t.0.join("a.png"),
            &t.0.join("s1"),
            &p,
            soon(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Cancelled);
        let past = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
        let err = stage_import(
            ImportKind::File,
            &t.0.join("a.png"),
            &t.0.join("s2"),
            &Progress::default(),
            past,
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Timeout);
    }

    #[test]
    fn indexed_poster_uses_initial_palette_and_layer_offsets() {
        let t = tmp("indexed");
        let src = t.0.join("scene");
        std::fs::create_dir(&src).unwrap();
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, 2, 2);
            enc.set_color(png::ColorType::Indexed);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_palette(vec![0, 0, 255, 255, 255, 0]);
            enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[0, 1, 1, 0]).unwrap();
        }
        std::fs::write(src.join("p.png"), png).unwrap();
        std::fs::write(
            src.join("scene.json"),
            br##"{"version":1,"title":"Cycle","canvas":{"width":4,"height":2,"background":"#ff0000","sampling":"nearest"},"layers":[{"id":"p","type":"indexed","file":"p.png","x":2,"y":0,"opacity":1,"cycles":[{"first":0,"last":1,"step_ms":100,"direction":"forward","interpolation":"step"}]}]}"##,
        )
        .unwrap();
        let staged = stage_import(
            ImportKind::Folder,
            &src,
            &t.0.join("stage"),
            &Progress::default(),
            soon(),
        )
        .unwrap();
        assert!(
            staged.entry.native_still.is_none(),
            "palette cycling is not a native still"
        );
        let poster = render_poster(&staged.dir, 4, 2).unwrap();
        assert_eq!(
            &poster.rgba[0..4],
            &[255, 0, 0, 255],
            "background left of the layer"
        );
        assert_eq!(&poster.rgba[8..12], &[0, 0, 255, 255], "palette index 0");
        assert_eq!(&poster.rgba[12..16], &[255, 255, 0, 255], "palette index 1");
    }
}
