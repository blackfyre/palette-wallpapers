//! Profile mutations over the durable state (handover §2.4, §4.4). Pure functions: the core
//! checks revisions, commits and presents.

use ipc_contract::{
    ErrorCode, Field, Fps, Overrides, PlaybackMode, Profile, ProfilePatch, Scaling, Source,
    SpeedMilli, Target, WallpaperId,
};

use crate::state::{OverridesRec, ProfileRec, State};

/// What the caller knows about outputs at mutation time.
pub trait OutputView {
    /// Whether the persistent output is connected now.
    fn is_connected(&self, id: &str) -> bool;
}

/// Mutation failure, mapped to an error code by the core.
pub type Fail = ErrorCode;

enum Edit<'a> {
    Default(&'a mut Profile),
    Display(&'a mut Overrides),
}

/// Runs `edit` on the default profile or a display's overrides and writes the result back.
/// Returns whether anything changed.
fn edit_target(
    state: &mut State,
    target: &Target,
    edit: impl FnOnce(Edit<'_>),
) -> Result<bool, Fail> {
    match target {
        Target::Default => {
            let mut p = state
                .default_profile
                .to_profile()
                .map_err(|_| ErrorCode::IoFailure)?;
            edit(Edit::Default(&mut p));
            let rec = ProfileRec::from_profile(&p);
            let changed = rec != state.default_profile;
            state.default_profile = rec;
            Ok(changed)
        }
        Target::Display(id) => {
            let out = state
                .outputs
                .iter_mut()
                .find(|o| o.id == id.as_str())
                .ok_or(ErrorCode::NotFound)?;
            let mut o = out
                .overrides
                .to_overrides()
                .map_err(|_| ErrorCode::IoFailure)?;
            edit(Edit::Display(&mut o));
            let rec = OverridesRec::from_overrides(&o);
            let changed = rec != out.overrides;
            out.overrides = rec;
            Ok(changed)
        }
    }
}

fn set_source(edit: Edit<'_>, source: Source) {
    match edit {
        Edit::Default(p) => p.source = source,
        Edit::Display(o) => o.source = Some(source),
    }
}

fn set_playback_fields(
    edit: &mut Edit<'_>,
    mode: Option<PlaybackMode>,
    speed: Option<SpeedMilli>,
    fps: Option<Fps>,
) {
    match edit {
        Edit::Default(p) => {
            if let Some(m) = mode {
                p.playback.mode = m;
            }
            if let Some(s) = speed {
                p.playback.speed_milli = s;
            }
            if let Some(f) = fps {
                p.playback.fps = f;
            }
        }
        Edit::Display(o) => {
            if mode.is_some() {
                o.mode = mode;
            }
            if speed.is_some() {
                o.speed_milli = speed;
            }
            if fps.is_some() {
                o.fps = fps;
            }
        }
    }
}

fn set_scaling_field(edit: &mut Edit<'_>, scaling: Scaling) {
    match edit {
        Edit::Default(p) => p.scaling = scaling,
        Edit::Display(o) => o.scaling = Some(scaling),
    }
}

fn require_known_display(state: &State, target: &Target) -> Result<(), Fail> {
    if let Target::Display(id) = target
        && !state.outputs.iter().any(|o| o.id == id.as_str())
    {
        return Err(ErrorCode::NotFound);
    }
    Ok(())
}

/// Puts `id` at the front of recents, distinct, at most three.
pub fn push_recent(state: &mut State, id: &WallpaperId) {
    state.recents.retain(|r| r != id.as_str());
    state.recents.insert(0, id.as_str().to_owned());
    state.recents.truncate(3);
}

/// Apply: source plus explicitly supplied non-source fields, one mutation. The caller has
/// checked that the wallpaper exists and can be presented. Returns whether anything changed.
///
/// # Errors
/// `NotFound` for an unknown display, `UnsupportedOutput` for a disconnected one.
pub fn apply(
    state: &mut State,
    outputs: &impl OutputView,
    target: &Target,
    wallpaper: &WallpaperId,
    patch: Option<ProfilePatch>,
) -> Result<bool, Fail> {
    require_known_display(state, target)?;
    if let Target::Display(id) = target
        && !outputs.is_connected(id.as_str())
    {
        return Err(ErrorCode::UnsupportedOutput);
    }
    let changed = edit_target(state, target, |mut e| {
        if let Some(p) = patch {
            set_playback_fields(&mut e, p.mode(), p.speed_milli(), p.fps());
            if let Some(s) = p.scaling() {
                set_scaling_field(&mut e, s);
            }
        }
        set_source(e, Source::Managed(wallpaper.clone()));
    })?;
    if changed {
        push_recent(state, wallpaper);
    }
    Ok(changed)
}

/// SetPlayback: only present fields; explicit display values override the default.
///
/// # Errors
/// `NotFound` for an unknown display.
pub fn set_playback(
    state: &mut State,
    target: &Target,
    mode: Option<PlaybackMode>,
    speed: Option<SpeedMilli>,
    fps: Option<Fps>,
) -> Result<bool, Fail> {
    require_known_display(state, target)?;
    edit_target(state, target, |mut e| {
        set_playback_fields(&mut e, mode, speed, fps)
    })
}

/// SetScaling.
///
/// # Errors
/// `NotFound` for an unknown display.
pub fn set_scaling(state: &mut State, target: &Target, scaling: Scaling) -> Result<bool, Fail> {
    require_known_display(state, target)?;
    edit_target(state, target, |mut e| set_scaling_field(&mut e, scaling))
}

/// RestoreNative: source native for the chosen target only; other fields stay.
///
/// # Errors
/// `NotFound` for an unknown display.
pub fn restore_native(state: &mut State, target: &Target) -> Result<bool, Fail> {
    require_known_display(state, target)?;
    edit_target(state, target, |e| set_source(e, Source::Native))
}

/// ClearOverride: removes the listed fields; absent fields are a no-op. A disconnected
/// display left with no overrides is forgotten.
///
/// # Errors
/// `NotFound` for an unknown display.
pub fn clear_override(
    state: &mut State,
    outputs: &impl OutputView,
    display: &str,
    fields: &[Field],
) -> Result<bool, Fail> {
    let target =
        Target::Display(ipc_contract::OutputId::parse(display).map_err(|_| ErrorCode::NotFound)?);
    require_known_display(state, &target)?;
    let mut changed = edit_target(state, &target, |e| {
        if let Edit::Display(o) = e {
            for f in fields {
                match f {
                    Field::Source => o.source = None,
                    Field::Mode => o.mode = None,
                    Field::SpeedMilli => o.speed_milli = None,
                    Field::Fps => o.fps = None,
                    Field::Scaling => o.scaling = None,
                }
            }
        }
    })?;
    if !outputs.is_connected(display) {
        let before = state.outputs.len();
        state
            .outputs
            .retain(|o| !(o.id == display && o.overrides == OverridesRec::default()));
        changed |= state.outputs.len() != before;
    }
    Ok(changed)
}

/// Remove: membership, recents and every source reference in one state change. References
/// become native; nothing is guessed from recents.
///
/// # Errors
/// `NotFound` when the entry does not exist.
pub fn remove(state: &mut State, wallpaper: &WallpaperId) -> Result<(), Fail> {
    let id = wallpaper.as_str();
    let before = state.library.len();
    state.library.retain(|e| e.id != id);
    if state.library.len() == before {
        return Err(ErrorCode::NotFound);
    }
    state.recents.retain(|r| r != id);
    if state.default_profile.source.wallpaper_id.as_deref() == Some(id) {
        state.default_profile.source = crate::state::SourceRec::from_source(&Source::Native);
    }
    for o in &mut state.outputs {
        if let Some(s) = &o.overrides.source
            && s.wallpaper_id.as_deref() == Some(id)
        {
            o.overrides.source = Some(crate::state::SourceRec::from_source(&Source::Native));
        }
    }
    if state.pending_cleanup.len() < crate::state::MAX_PENDING_CLEANUP {
        state.pending_cleanup.push(id.to_owned());
    }
    Ok(())
}

/// Effective profile of an output record: overrides resolved field by field.
#[cfg(test)]
#[must_use]
pub fn effective(state: &State, overrides: &OverridesRec) -> Profile {
    let default = state
        .default_profile
        .to_profile()
        .unwrap_or_else(|_| crate::state::initial_profile());
    overrides
        .to_overrides()
        .unwrap_or_default()
        .resolve(&default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Entry, FileRec, OutputRec};

    const W1: &str = "11111111-1111-4111-8111-111111111111";
    const W2: &str = "22222222-2222-4222-8222-222222222222";
    const W3: &str = "33333333-3333-4333-8333-333333333333";
    const W4: &str = "44444444-4444-4444-8444-444444444444";
    const A: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const B: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

    struct Conn(Vec<&'static str>);
    impl OutputView for Conn {
        fn is_connected(&self, id: &str) -> bool {
            self.0.contains(&id)
        }
    }

    fn entry(id: &str) -> Entry {
        Entry {
            id: id.into(),
            title: "t".into(),
            author: None,
            license: None,
            source: None,
            asset_types: vec!["image".into()],
            encoded_bytes: 1,
            files: vec![FileRec {
                path: "image.png".into(),
                size: 1,
            }],
            native_still: None,
        }
    }

    fn state() -> State {
        let mut s = State::default();
        for w in [W1, W2, W3, W4] {
            s.library.push(entry(w));
        }
        for o in [A, B] {
            s.outputs.push(OutputRec {
                id: o.into(),
                connector: "DP-1".into(),
                make: None,
                model: None,
                serial: None,
                overrides: OverridesRec::default(),
            });
        }
        s
    }

    fn wid(s: &str) -> WallpaperId {
        WallpaperId::parse(s).unwrap()
    }
    fn disp(s: &str) -> Target {
        Target::Display(ipc_contract::OutputId::parse(s).unwrap())
    }
    fn eff(s: &State, o: &str) -> Profile {
        effective(s, &s.outputs.iter().find(|x| x.id == o).unwrap().overrides)
    }

    #[test]
    fn first_start_defaults() {
        let p = State::default().default_profile.to_profile().unwrap();
        assert_eq!(p.source, Source::Native);
        assert_eq!(p.playback.mode, PlaybackMode::Playing);
        assert_eq!(p.playback.speed_milli.get(), 1000);
        assert_eq!(p.playback.fps.get(), 30);
        assert_eq!(p.scaling, Scaling::Fill);
    }

    #[test]
    fn explicit_value_equal_to_default_survives_default_change() {
        let mut s = state();
        set_playback(&mut s, &disp(A), None, None, Fps::new(30)).unwrap();
        set_playback(&mut s, &Target::Default, None, None, Fps::new(60)).unwrap();
        assert_eq!(eff(&s, A).playback.fps.get(), 30);
        assert_eq!(eff(&s, B).playback.fps.get(), 60);
    }

    #[test]
    fn assign_keeps_speed_and_assign_to_default_affects_only_inheriting() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        set_playback(&mut s, &disp(B), None, SpeedMilli::new(2000), None).unwrap();
        apply(&mut s, &c, &disp(B), &wid(W2), None).unwrap();
        assert_eq!(eff(&s, B).playback.speed_milli.get(), 2000);
        apply(&mut s, &c, &Target::Default, &wid(W1), None).unwrap();
        assert_eq!(eff(&s, A).source, Source::Managed(wid(W1)));
        assert_eq!(eff(&s, B).source, Source::Managed(wid(W2)));
    }

    #[test]
    fn default_pause_is_not_global() {
        let mut s = state();
        set_playback(&mut s, &disp(B), Some(PlaybackMode::Playing), None, None).unwrap();
        set_playback(
            &mut s,
            &Target::Default,
            Some(PlaybackMode::Paused),
            None,
            None,
        )
        .unwrap();
        assert_eq!(eff(&s, B).playback.mode, PlaybackMode::Playing);
        assert_eq!(eff(&s, A).playback.mode, PlaybackMode::Paused);
    }

    #[test]
    fn restore_native_default_keeps_display_override() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        apply(&mut s, &c, &disp(B), &wid(W2), None).unwrap();
        apply(&mut s, &c, &Target::Default, &wid(W1), None).unwrap();
        restore_native(&mut s, &Target::Default).unwrap();
        assert_eq!(eff(&s, B).source, Source::Managed(wid(W2)));
        assert_eq!(eff(&s, A).source, Source::Native);
        set_scaling(&mut s, &disp(B), Scaling::Fit).unwrap();
        restore_native(&mut s, &disp(B)).unwrap();
        assert_eq!(eff(&s, B).source, Source::Native);
        assert_eq!(eff(&s, B).scaling, Scaling::Fit);
    }

    #[test]
    fn apply_with_patch_writes_source_and_scaling_only() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        let patch = ProfilePatch::new(None, None, None, Some(Scaling::Fit));
        apply(&mut s, &c, &disp(B), &wid(W1), patch).unwrap();
        let o = s
            .outputs
            .iter()
            .find(|o| o.id == B)
            .unwrap()
            .overrides
            .to_overrides()
            .unwrap();
        assert_eq!(o.scaling, Some(Scaling::Fit));
        assert_eq!(o.source, Some(Source::Managed(wid(W1))));
        assert_eq!(o.fps, None);
    }

    #[test]
    fn repeat_apply_is_idempotent() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        assert!(apply(&mut s, &c, &Target::Default, &wid(W1), None).unwrap());
        apply(&mut s, &c, &Target::Default, &wid(W2), None).unwrap();
        let before = s.clone();
        assert!(!apply(&mut s, &c, &Target::Default, &wid(W2), None).unwrap());
        assert_eq!(s, before, "no recents reorder on a no-change apply");
    }

    #[test]
    fn apply_to_disconnected_display_is_unsupported() {
        let mut s = state();
        let c = Conn(vec![A]);
        assert_eq!(
            apply(&mut s, &c, &disp(B), &wid(W1), None),
            Err(ErrorCode::UnsupportedOutput)
        );
    }

    #[test]
    fn recents_rules() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        for w in [W1, W2, W3, W4] {
            apply(&mut s, &c, &Target::Default, &wid(w), None).unwrap();
        }
        assert_eq!(s.recents, vec![W4, W3, W2]);
        apply(&mut s, &c, &disp(A), &wid(W3), None).unwrap();
        assert_eq!(s.recents, vec![W3, W4, W2]);
        remove(&mut s, &wid(W4)).unwrap();
        assert_eq!(s.recents, vec![W3, W2]);
    }

    #[test]
    fn clear_override_absent_field_and_forget_disconnected() {
        let mut s = state();
        assert!(!clear_override(&mut s, &Conn(vec![A, B]), A, &[Field::Scaling]).unwrap());
        set_playback(&mut s, &disp(B), None, None, Fps::new(5)).unwrap();
        clear_override(&mut s, &Conn(vec![A]), B, Field::ALL).unwrap();
        assert!(!s.outputs.iter().any(|o| o.id == B), "forgotten");
    }

    #[test]
    fn remove_resets_references_to_native() {
        let mut s = state();
        let c = Conn(vec![A, B]);
        apply(&mut s, &c, &Target::Default, &wid(W1), None).unwrap();
        apply(
            &mut s,
            &c,
            &disp(B),
            &wid(W1),
            ProfilePatch::new(None, None, Fps::new(5), None),
        )
        .unwrap();
        remove(&mut s, &wid(W1)).unwrap();
        assert_eq!(
            s.default_profile.to_profile().unwrap().source,
            Source::Native
        );
        let o = s
            .outputs
            .iter()
            .find(|o| o.id == B)
            .unwrap()
            .overrides
            .to_overrides()
            .unwrap();
        assert_eq!(o.source, Some(Source::Native));
        assert_eq!(o.fps, Fps::new(5));
        assert!(s.validate().is_ok());
        assert_eq!(remove(&mut s, &wid(W1)), Err(ErrorCode::NotFound));
    }
}
