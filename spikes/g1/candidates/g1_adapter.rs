// SPDX-License-Identifier: MPL-2.0
//
// G1 spike only (openspec/changes/prove-cosmic-platform-feasibility). Not for
// shipping. Built into cosmic-bg 1.12.0 by spikes/g1/candidates/build.sh.
//
// An isolated renderer adapter inside cosmic-bg. Outputs listed in
// ~/.config/palette-wallpapers-g1/managed show a GPU test pattern; every other
// output runs the stock native code path unchanged. The stock configuration
// keys (com.system76.CosmicBackground.*) are never written.
//
// Candidate 1 (default build): the pattern is presented on a wl_subsurface
// placed above cosmic-bg's own layer surface, with an empty input region.
// Candidate 2 (feature g1-candidate2): the pattern is presented on cosmic-bg's
// layer surface itself, and the stock shm drawing skips that surface. It also
// presents a frame only after the previous frame's wl_surface.frame callback,
// and stops presenting and stops scene time while callbacks are withheld, as
// cosmic-comp does for a hidden surface, for example behind the lock screen
// (G1 finding F10, g1_gpu::pacing). Candidate 1's subsurface received no frame
// callbacks in a nested cosmic-comp, so candidate 1 keeps timer-only pacing.
//
// Both candidates:
// - call unset_show_on_lock on managed outputs' layer surfaces, and
//   set_show_on_lock again when the output returns to native;
// - pace frames with a 30 fps timer on CLOCK_MONOTONIC, so scene time stops
//   during suspend and no missed frames are replayed after resume;
// - on GPU device loss (real or injected) release GPU resources, show native,
//   and retry once after 5 s;
// - exit with a non-zero code on fatal errors, so launch-pad restarts them.

use std::ptr::NonNull;
use std::time::{Duration, Instant};

use g1_evidence::{Evidence, Injection, Managed, json};
use g1_gpu::pacing::{Action, Change, HIDDEN_AFTER, Pacer};
use g1_gpu::{AdapterPref, FrameResult, Gpu, Target};
use sctk::compositor::Region;
use sctk::output::OutputInfo;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::client::protocol::wl_output::{self, WlOutput};
use sctk::reexports::client::protocol::wl_subsurface::WlSubsurface;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy};
use sctk::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::SurfaceKind;

use crate::{CosmicBg, LayerKind};

pub const CANDIDATE: u8 = if cfg!(feature = "g1-candidate2") {
    2
} else {
    1
};
const FRAME_PERIOD: Duration = Duration::from_micros(33_333);
const RETRY_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug)]
enum GpuState {
    Untried,
    Ready,
    /// Native fallback after a loss; one retry at the given time.
    RetryAt(Instant),
    /// Native fallback for the rest of this process.
    Unavailable,
}

struct ManagedOutput {
    output: WlOutput,
    name: String,
    parent: WlSurface,
    /// Candidate 1 only: the subsurface the pattern is presented on.
    child: Option<(WlSurface, WlSubsurface, WpViewport)>,
    target: Option<Target>,
    logical: (u32, u32),
    scale120: u32,
    frames: u64,
    frames_window: u64,
    /// Candidate 2 only: frame-callback gating and the scene clock of this output.
    pacer: Option<Pacer>,
}

/// (output, name, layer surface, logical size, output info) of one stock layer.
type LayerSnapshot = (
    WlOutput,
    String,
    WlSurface,
    Option<(u32, u32)>,
    Option<OutputInfo>,
);

pub struct G1 {
    pub ev: Evidence,
    conn: Connection,
    managed: Managed,
    gpu: Option<Gpu>,
    state: GpuState,
    retry_used: bool,
    outputs: Vec<ManagedOutput>,
    start: Instant,
}

impl std::fmt::Debug for G1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "G1(candidate {CANDIDATE})")
    }
}

impl G1 {
    pub fn new(conn: Connection) -> Self {
        let ev = Evidence::open(
            &format!("cosmic-bg-candidate{CANDIDATE}"),
            json!({
                "candidate": CANDIDATE,
                "surface_strategy": if CANDIDATE == 1 { "subsurface above cosmic-bg layer" } else { "cosmic-bg layer surface itself" },
                "base": "cosmic-bg 1.12.0 (54c39c4f)",
                "path_local_bin_first": path_order(),
            }),
        );
        G1 {
            ev,
            conn,
            managed: Managed::None,
            gpu: None,
            state: GpuState::Untried,
            retry_used: false,
            outputs: Vec::new(),
            start: Instant::now(),
        }
    }
}

/// Whether ~/.local/bin precedes /usr/bin in PATH (how the session found this binary).
fn path_order() -> Option<bool> {
    let path = std::env::var("PATH").ok()?;
    let home = std::env::var("HOME").ok()?;
    let local = format!("{home}/.local/bin");
    let dirs: Vec<&str> = path.split(':').collect();
    let l = dirs.iter().position(|d| *d == local)?;
    let u = dirs.iter().position(|d| *d == "/usr/bin")?;
    Some(l < u)
}

fn output_json(info: &OutputInfo) -> g1_evidence::Value {
    let mode = info.modes.iter().find(|m| m.current);
    json!({
        "name": info.name,
        "transform": format!("{:?}", info.transform),
        "scale_factor": info.scale_factor,
        "logical_size": info.logical_size,
        "mode": mode.map(|m| json!({"w": m.dimensions.0, "h": m.dimensions.1, "refresh_mhz": m.refresh_rate})),
    })
}

/// Scale in 1/120 units from the current mode over the logical width. COSMIC 1.12
/// was observed not to resend preferred_scale after a scale change (G1 phase 1).
fn derived_scale120(info: &OutputInfo, logical: (u32, u32)) -> Option<u32> {
    let mode = info.modes.iter().find(|m| m.current)?;
    let rotated = matches!(
        info.transform,
        wl_output::Transform::_90
            | wl_output::Transform::_270
            | wl_output::Transform::Flipped90
            | wl_output::Transform::Flipped270
    );
    let pw = if rotated {
        mode.dimensions.1
    } else {
        mode.dimensions.0
    } as f64;
    (logical.0 > 0).then(|| (pw / logical.0 as f64 * 120.0).round() as u32)
}

/// Scene time of a managed output: its pacer's clock (candidate 2) or
/// CLOCK_MONOTONIC since the adapter started (candidate 1).
fn scene_time(pacer: Option<&Pacer>, start: Instant, now: Instant) -> Duration {
    pacer.map_or(now.saturating_duration_since(start), |p| p.scene_time(now))
}

/// Insert the adapter's timers into cosmic-bg's event loop.
pub fn install(handle: &sctk::reexports::calloop::LoopHandle<'static, CosmicBg>) {
    let _ = handle.insert_source(Timer::from_duration(FRAME_PERIOD), |_, _, bg| {
        bg.g1_render();
        TimeoutAction::ToDuration(FRAME_PERIOD)
    });
    let _ = handle.insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, bg| {
        bg.g1_control();
        TimeoutAction::ToDuration(Duration::from_secs(1))
    });
}

impl CosmicBg {
    /// Called by new_layer() for every stock layer surface.
    pub fn g1_layer_created(&self, info: &OutputInfo, surface: &WlSurface, show_on_lock: bool) {
        self.g1.ev.event(
            "layer_created",
            json!({
                "output": output_json(info),
                "layer": "Background",
                "namespace": "wallpaper",
                "surface_id": surface.id().protocol_id(),
                "show_on_lock": show_on_lock,
                "seat_bound": false,
            }),
        );
    }

    /// Called by the stock configure handler after it records the new size.
    pub fn g1_configured(&mut self, surface: &WlSurface, size: (u32, u32)) {
        let info = self
            .wallpapers
            .iter()
            .flat_map(|w| w.layers.iter())
            .find(|l| l.is_layer() && l.surface() == surface)
            .and_then(|l| self.output_state.info(&l.wl_output));
        self.g1.ev.event(
            "configure",
            json!({
                "surface_id": surface.id().protocol_id(),
                "logical": [size.0, size.1],
                "output": info.as_ref().map(output_json),
            }),
        );
        self.g1_sync();
    }

    /// Release the GPU target for an output before its layer surface is dropped.
    pub fn g1_release_output(&mut self, output: &WlOutput, why: &str) {
        let idx: Vec<usize> = (0..self.g1.outputs.len())
            .filter(|&i| &self.g1.outputs[i].output == output)
            .collect();
        for i in idx.into_iter().rev() {
            self.g1_unmanage(i, why, false);
        }
    }

    /// Release the GPU target that presents on, or above, `surface`.
    pub fn g1_release_surface(&mut self, surface: &WlSurface, why: &str) {
        if let Some(i) = self.g1.outputs.iter().position(|m| &m.parent == surface) {
            self.g1_unmanage(i, why, false);
        }
    }

    /// Bring the managed set in line with the control file, layer sizes and GPU state.
    pub fn g1_sync(&mut self) {
        let gpu_ok = matches!(self.g1.state, GpuState::Untried | GpuState::Ready);
        // Snapshot of the stock layer surfaces: (output, name, surface, size, info).
        let layers: Vec<LayerSnapshot> = self
            .wallpapers
            .iter()
            .flat_map(|w| w.layers.iter())
            .filter(|l| l.is_layer())
            .map(|l| {
                let info = self.output_state.info(&l.wl_output);
                let name = info
                    .as_ref()
                    .and_then(|i| i.name.clone())
                    .unwrap_or_default();
                (l.wl_output.clone(), name, l.surface().clone(), l.size, info)
            })
            .collect();

        // Drop managed outputs whose layer is gone or which should be native now.
        for i in (0..self.g1.outputs.len()).rev() {
            let m = &self.g1.outputs[i];
            let still = layers
                .iter()
                .any(|(_, name, s, _, _)| s == &m.parent && name == &m.name);
            if !still || !gpu_ok || !self.g1.managed.contains(&m.name) {
                let why = if !still {
                    "layer_gone"
                } else if !gpu_ok {
                    "gpu_unavailable"
                } else {
                    "native_selected"
                };
                self.g1_unmanage(i, why, true);
            }
        }

        if !gpu_ok {
            return;
        }
        for (output, name, surface, size, info) in layers {
            if !self.g1.managed.contains(&name) {
                continue;
            }
            let Some(size) = size.filter(|s| s.0 > 0 && s.1 > 0) else {
                continue;
            };
            let scale120 = info
                .as_ref()
                .and_then(|i| derived_scale120(i, size))
                .or_else(|| {
                    self.wallpapers
                        .iter()
                        .flat_map(|w| w.layers.iter())
                        .find(|l| l.surface() == &surface)
                        .and_then(|l| l.fractional_scale)
                })
                .unwrap_or(120);
            let existing = self.g1.outputs.iter().position(|m| m.parent == surface);
            let i = match existing {
                Some(i) => i,
                None => match self.g1_manage(output, name, surface, size, scale120) {
                    Some(i) => i,
                    None => continue,
                },
            };
            let m = &self.g1.outputs[i];
            if m.logical != size || m.scale120 != scale120 || m.target.is_none() {
                self.g1_configure(i, size, scale120);
            }
        }
        // GPU initialisation can fail inside the loop: return those outputs to native.
        if !matches!(self.g1.state, GpuState::Untried | GpuState::Ready) {
            for i in (0..self.g1.outputs.len()).rev() {
                self.g1_unmanage(i, "gpu_unavailable", true);
            }
        }
    }

    fn g1_manage(
        &mut self,
        output: WlOutput,
        name: String,
        parent: WlSurface,
        size: (u32, u32),
        scale120: u32,
    ) -> Option<usize> {
        let child = if CANDIDATE == 1 {
            let sub = self.subcompositor.as_ref()?;
            let surface = self.compositor_state.create_surface(&self.qh);
            let subsurface = sub.get_subsurface(&surface, &parent, &self.qh, ());
            subsurface.set_desync();
            subsurface.set_position(0, 0);
            subsurface.place_above(&parent);
            if let Ok(region) = Region::new(&self.compositor_state) {
                surface.set_input_region(Some(region.wl_region()));
            }
            let viewport = self.viewporter.get_viewport(&surface, &self.qh, ());
            Some((surface, subsurface, viewport))
        } else {
            None
        };
        self.g1_show_on_lock(&parent, false);
        if CANDIDATE == 2 {
            for w in &mut self.wallpapers {
                for l in &mut w.layers {
                    if l.is_layer() && l.surface() == &parent {
                        l.g1_managed = true;
                    }
                }
            }
        }
        parent.commit();
        self.g1.ev.event(
            "managed_on",
            json!({
                "output": name,
                "parent_surface_id": parent.id().protocol_id(),
                "present_surface_id": child.as_ref().map(|c| c.0.id().protocol_id()).unwrap_or(parent.id().protocol_id()),
                "subsurface": child.is_some(),
                "input_region": if child.is_some() { "empty (subsurface)" } else { "stock layer surface (none set)" },
            }),
        );
        self.g1.outputs.push(ManagedOutput {
            output,
            name,
            parent,
            child,
            target: None,
            logical: size,
            scale120,
            frames: 0,
            frames_window: 0,
            pacer: (CANDIDATE == 2).then(|| Pacer::new(self.g1.start, HIDDEN_AFTER)),
        });
        Some(self.g1.outputs.len() - 1)
    }

    fn g1_show_on_lock(&self, parent: &WlSurface, show: bool) {
        let Some(mgr) = self.session_lock_layer_manager.as_ref() else {
            self.g1
                .ev
                .event("show_on_lock", json!({ "available": false }));
            return;
        };
        let layer = self
            .wallpapers
            .iter()
            .flat_map(|w| w.layers.iter())
            .find_map(|l| match &l.kind {
                LayerKind::Layer(layer) if layer.wl_surface() == parent => Some(layer),
                _ => None,
            });
        if let Some(layer) = layer
            && let SurfaceKind::Wlr(wlr) = layer.kind()
        {
            if show {
                mgr.set_show_on_lock(wlr);
            } else {
                mgr.unset_show_on_lock(wlr);
            }
            self.g1.ev.event(
                "show_on_lock",
                json!({ "surface_id": parent.id().protocol_id(), "show": show }),
            );
        }
    }

    fn g1_configure(&mut self, i: usize, size: (u32, u32), scale120: u32) {
        if self.g1.gpu.is_none() {
            self.g1_init_gpu(i);
        }
        let Some(gpu) = self.g1.gpu.as_ref() else {
            return;
        };
        let m = &mut self.g1.outputs[i];
        m.logical = size;
        m.scale120 = scale120;
        let present = m
            .child
            .as_ref()
            .map(|c| c.0.clone())
            .unwrap_or(m.parent.clone());
        if m.target.is_none() {
            let ptr = NonNull::new(present.id().as_ptr().cast());
            // SAFETY: the surface is alive; g1_unmanage drops the target before it
            // destroys or releases the surface.
            match ptr.map(|p| unsafe { gpu.target(p) }) {
                Some(Ok(t)) => m.target = Some(t),
                Some(Err(e)) => {
                    self.g1
                        .ev
                        .event("gpu_target_failed", json!({ "output": m.name, "error": e }));
                    return;
                }
                None => return,
            }
        }
        let (bw, bh) = (
            (size.0 * scale120).div_ceil(120),
            (size.1 * scale120).div_ceil(120),
        );
        if let Some((_, _, vp)) = &m.child {
            vp.set_destination(size.0 as i32, size.1 as i32);
        } else if let Some(l) = self
            .wallpapers
            .iter()
            .flat_map(|w| w.layers.iter())
            .find(|l| l.surface() == &m.parent)
        {
            l.viewport.set_destination(size.0 as i32, size.1 as i32);
        }
        let Some(t) = m.target.as_mut() else { return };
        t.hue = g1_gpu::hue_for(&m.name);
        let info = t.configure(gpu, bw, bh);
        self.g1.ev.event(
            "swapchain_configured",
            json!({ "output": m.name, "logical": [size.0, size.1], "scale": scale120 as f64 / 120.0, "swapchain": info }),
        );
    }

    fn g1_init_gpu(&mut self, i: usize) {
        let m = &self.g1.outputs[i];
        let present = m
            .child
            .as_ref()
            .map(|c| c.0.clone())
            .unwrap_or(m.parent.clone());
        let display = NonNull::new(self.g1.conn.backend().display_ptr().cast());
        let surf = NonNull::new(present.id().as_ptr().cast());
        let ev = &self.g1.ev;
        let mut report = |name: &str, v: g1_evidence::Value| ev.event(name, v);
        let res = match (display, surf) {
            // SAFETY: live connection and surface; see g1_configure.
            (Some(d), Some(s)) => unsafe { Gpu::new(d, s, &AdapterPref::Auto, &mut report) },
            _ => Err("null wayland pointer".into()),
        };
        match res {
            Ok((gpu, target)) => {
                self.g1.outputs[i].target = Some(target);
                self.g1.gpu = Some(gpu);
                self.g1.state = GpuState::Ready;
            }
            Err(e) => {
                // No silent software fallback and no busy retries (handover §4.3).
                self.g1.ev.event("gpu_init_failed", json!({ "error": e }));
                self.g1.state = GpuState::Unavailable;
            }
        }
    }

    /// Return output `i` to native. `redraw` is false when its layer is going away.
    fn g1_unmanage(&mut self, i: usize, why: &str, redraw: bool) {
        let mut m = self.g1.outputs.remove(i);
        drop(m.target.take());
        if let Some((surface, subsurface, viewport)) = m.child.take() {
            viewport.destroy();
            subsurface.destroy();
            surface.destroy();
        }
        if redraw {
            self.g1_show_on_lock(&m.parent, true);
            for w in &mut self.wallpapers {
                let mut hit = false;
                for l in &mut w.layers {
                    if l.is_layer() && l.surface() == &m.parent {
                        l.g1_managed = false;
                        l.needs_redraw = true;
                        hit = true;
                    }
                }
                if hit {
                    w.draw();
                }
            }
            m.parent.commit();
        }
        self.g1.ev.event(
            "managed_off",
            json!({ "output": m.name, "reason": why, "frames": m.frames, "native_redrawn": redraw }),
        );
    }

    fn g1_fallback(&mut self, reason: String) {
        self.g1.ev.event(
            "fallback_native",
            json!({ "reason": reason, "retry_available": !self.g1.retry_used }),
        );
        self.g1.state = if self.g1.retry_used {
            GpuState::Unavailable
        } else {
            GpuState::RetryAt(Instant::now() + RETRY_AFTER)
        };
        // Targets must go before the device.
        for i in (0..self.g1.outputs.len()).rev() {
            self.g1_unmanage(i, "gpu_fallback", true);
        }
        drop(self.g1.gpu.take());
    }

    pub fn g1_render(&mut self) {
        if !matches!(self.g1.state, GpuState::Ready) {
            return;
        }
        let mut lost = None;
        let Some(gpu) = self.g1.gpu.as_ref() else {
            return;
        };
        let qh = &self.qh;
        for m in &mut self.g1.outputs {
            let Some(target) = m.target.as_mut() else {
                continue;
            };
            let present = m.child.as_ref().map_or(&m.parent, |c| &c.0);
            let now = Instant::now();
            if let Some(pacer) = m.pacer.as_mut() {
                match pacer.action() {
                    Action::Wait => continue,
                    Action::Probe => {
                        // Hidden: an empty commit only asks when the surface shows again.
                        if pacer.needs_request() {
                            present.frame(qh, present.clone());
                            pacer.requested();
                        }
                        present.commit();
                        pacer.committed(now);
                        continue;
                    }
                    Action::Present => {}
                }
                if pacer.needs_request() {
                    // wgpu's present commits this request together with the frame.
                    present.frame(qh, present.clone());
                    pacer.requested();
                }
            }
            let t = scene_time(m.pacer.as_ref(), self.g1.start, now).as_secs_f32();
            match target.render(gpu, t, m.frames) {
                FrameResult::Presented => {
                    if let Some(pacer) = m.pacer.as_mut() {
                        pacer.committed(Instant::now());
                    }
                    m.frames += 1;
                    m.frames_window += 1;
                }
                FrameResult::Reconfigure(_) => {
                    let (bw, bh) = (
                        (m.logical.0 * m.scale120).div_ceil(120),
                        (m.logical.1 * m.scale120).div_ceil(120),
                    );
                    target.configure(gpu, bw, bh);
                }
                FrameResult::Skipped(_) => {}
                FrameResult::Lost => {
                    lost = Some(gpu.lost_reason().unwrap_or_else(|| "surface lost".into()));
                }
            }
        }
        if let Some(reason) = lost {
            self.g1_fallback(reason);
        }
    }

    /// Called by the stock frame-callback handler for every surface.
    pub fn g1_frame_done(&mut self, surface: &WlSurface) {
        let now = Instant::now();
        let Some(m) = self
            .g1
            .outputs
            .iter_mut()
            .find(|m| m.child.as_ref().map_or(&m.parent, |c| &c.0) == surface)
        else {
            return;
        };
        let Some(pacer) = m.pacer.as_mut() else {
            return;
        };
        let Some(change) = pacer.frame_done(now) else {
            return;
        };
        let (event, reason) = match change {
            Change::Hidden => ("render_paused", "frame callbacks withheld"),
            Change::Visible => ("render_resumed", "frame callbacks answered"),
        };
        self.g1.ev.event(
            event,
            json!({
                "output": m.name,
                "reason": reason,
                "frames_total": m.frames,
                "scene_time_s": pacer.scene_time(now).as_secs_f64(),
            }),
        );
    }

    pub fn g1_control(&mut self) {
        // Per-second frame report. Scene time is CLOCK_MONOTONIC, which stops in
        // suspend, minus the time the surface was hidden.
        let now = Instant::now();
        for m in &mut self.g1.outputs {
            self.g1.ev.event(
                "fps",
                json!({
                    "output": m.name,
                    "frames_last_second": m.frames_window,
                    "frames_total": m.frames,
                    "scene_time_s": scene_time(m.pacer.as_ref(), self.g1.start, now).as_secs_f64(),
                    "hidden": m.pacer.as_ref().is_some_and(|p| p.is_hidden(now)),
                    "logical": [m.logical.0, m.logical.1],
                    "scale": m.scale120 as f64 / 120.0,
                }),
            );
            m.frames_window = 0;
        }

        let managed = Managed::read();
        if managed != self.g1.managed {
            self.g1.ev.event(
                "managed_changed",
                json!({ "from": format!("{:?}", self.g1.managed), "to": format!("{managed:?}") }),
            );
            self.g1.managed = managed;
            self.g1_sync();
        }

        match Injection::take(&self.g1.ev) {
            Some(Injection::Panic) => {
                self.g1
                    .ev
                    .event("fatal", json!({ "cause": "injected panic" }));
                panic!("G1 injected panic");
            }
            Some(Injection::DeviceLost) => self.g1_fallback("injected device loss".into()),
            Some(Injection::Exit0) => {
                // launch-pad does not restart a process that exits with code 0
                // (launch-pad/src/lib.rs:483). Fatal paths therefore exit non-zero.
                self.g1.ev.event(
                    "fatal",
                    json!({ "cause": "injected unrecoverable error (exit0)", "exit_code": 1 }),
                );
                std::process::exit(1);
            }
            None => {}
        }

        if let Some(gpu) = self.g1.gpu.as_ref()
            && gpu.is_lost()
        {
            let reason = gpu.lost_reason().unwrap_or_default();
            self.g1_fallback(reason);
        }
        if let GpuState::RetryAt(at) = self.g1.state
            && Instant::now() >= at
        {
            self.g1.retry_used = true;
            self.g1.state = GpuState::Untried;
            self.g1.ev.event("gpu_retry", json!({}));
            self.g1_sync();
        }
    }
}
