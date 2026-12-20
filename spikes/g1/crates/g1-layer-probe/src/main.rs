//! g1-layer-probe: present a wgpu test pattern on a configured layer surface.
//!
//! Non-shipping G1 spike tool (OpenSpec change prove-cosmic-platform-feasibility,
//! task 2.1; test plan R6). Defaults keep it harmless in a live session: layer
//! `bottom` (never competes with cosmic-bg on `background`), exclusive zone -1,
//! no keyboard interactivity, an empty input region, no `wl_seat` bind and no
//! show-on-lock request.
//!
//! Usage:
//!   g1-layer-probe [--layer bottom|background] [--output <name>|all]
//!                  [--adapter auto|<name substring>] [--fps <n, 0 = frame callbacks only>]
//!                  [--duration <seconds, 0 = until SIGINT/SIGTERM>]
//!                  [--pace callback|timer]
//!
//! `--pace callback` (default) renders on `wl_surface.frame` callbacks, so the
//! rate follows the compositor (and stops while the compositor withholds
//! callbacks, for example when the surface is covered). `--pace timer` renders
//! from a timer at `--fps` (30 if 0) without frame callbacks.
//!
//! Evidence: `~/.local/state/palette-wallpapers-g1/g1-layer-probe-*.jsonl`.

use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use g1_evidence::{Evidence, json};
use g1_gpu::{AdapterPref, FrameResult, Gpu, Target};
use sctk::compositor::{CompositorHandler, CompositorState, Region};
use sctk::output::{OutputHandler, OutputInfo, OutputState};
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{EventLoop, LoopHandle};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::{wl_output, wl_surface};
use sctk::reexports::client::{Connection, Dispatch, Proxy, QueueHandle, Weak, delegate_noop};
use sctk::reexports::protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use sctk::reexports::protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use sctk::{
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, registry_handlers,
};

struct Args {
    layer: Layer,
    output: String,
    adapter: AdapterPref,
    fps: u32,
    duration: u64,
    timer_pace: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        layer: Layer::Bottom,
        output: "all".into(),
        adapter: AdapterPref::Auto,
        fps: 0,
        duration: 0,
        timer_pace: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--layer" => {
                a.layer = match v()?.as_str() {
                    "bottom" => Layer::Bottom,
                    "background" => Layer::Background,
                    other => return Err(format!("unsupported layer {other:?}")),
                }
            }
            "--output" => a.output = v()?,
            "--adapter" => a.adapter = AdapterPref::parse(&v()?),
            "--fps" => a.fps = v()?.parse().map_err(|e| format!("--fps: {e}"))?,
            "--duration" => a.duration = v()?.parse().map_err(|e| format!("--duration: {e}"))?,
            "--pace" => {
                a.timer_pace = match v()?.as_str() {
                    "callback" => false,
                    "timer" => true,
                    other => return Err(format!("unsupported pace {other:?}")),
                }
            }
            "--log" => {
                // Accepted for compatibility with the test plan; the log path is fixed.
                let _ = v()?;
            }
            "-h" | "--help" => {
                println!(
                    "g1-layer-probe [--layer bottom|background] [--output NAME|all] [--adapter auto|NAME] [--fps N] [--duration S] [--pace callback|timer]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(a)
}

struct ProbeSurface {
    wl_output: wl_output::WlOutput,
    name: String,
    layer: LayerSurface,
    viewport: wp_viewport::WpViewport,
    fractional: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    scale120: u32,
    logical: (u32, u32),
    target: Option<Target>,
    frames: u64,
    frames_window: u64,
    callbacks_window: u64,
    last_render: Option<Instant>,
    callback_pending: bool,
    configures: u32,
}

impl ProbeSurface {
    fn buffer_size(&self) -> (u32, u32) {
        (
            (self.logical.0 * self.scale120).div_ceil(120),
            (self.logical.1 * self.scale120).div_ceil(120),
        )
    }
}

struct Probe {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    viewporter: wp_viewporter::WpViewporter,
    fractional_mgr: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    conn: Connection,
    qh: QueueHandle<Probe>,
    args: Args,
    ev: Evidence,
    gpu: Option<Gpu>,
    gpu_failed: bool,
    surfaces: Vec<ProbeSurface>,
    start: Instant,
    exit: Option<i32>,
}

fn output_json(info: &OutputInfo) -> serde_json::Value {
    let mode = info.modes.iter().find(|m| m.current);
    json!({
        "name": info.name,
        "model": info.model,
        "transform": format!("{:?}", info.transform),
        "scale_factor": info.scale_factor,
        "logical_size": info.logical_size,
        "mode": mode.map(|m| json!({"w": m.dimensions.0, "h": m.dimensions.1, "refresh_mhz": m.refresh_rate})),
    })
}

impl Probe {
    fn wants(&self, name: &str) -> bool {
        self.args.output == "all" || self.args.output == name
    }

    fn add_output(&mut self, output: wl_output::WlOutput) {
        let Some(info) = self.outputs.info(&output) else {
            return;
        };
        let name = info.name.clone().unwrap_or_default();
        self.ev
            .event("output_added", json!({ "output": output_json(&info) }));
        if !self.wants(&name) || self.surfaces.iter().any(|s| s.wl_output == output) {
            return;
        }
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface.clone(),
            self.args.layer,
            Some("g1-layer-probe"),
            Some(&output),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        match Region::new(&self.compositor) {
            Ok(region) => surface.set_input_region(Some(region.wl_region())),
            Err(e) => self
                .ev
                .event("input_region_error", json!({ "error": e.to_string() })),
        }
        let viewport = self.viewporter.get_viewport(&surface, &self.qh, ());
        let fractional = self
            .fractional_mgr
            .as_ref()
            .map(|m| m.get_fractional_scale(&surface, &self.qh, surface.downgrade()));
        layer.commit();
        self.ev.event(
            "surface_created",
            json!({
                "output": name,
                "layer": format!("{:?}", self.args.layer),
                "namespace": "g1-layer-probe",
                "exclusive_zone": -1,
                "keyboard_interactivity": "None",
                "input_region": "empty",
                "surface_id": surface.id().protocol_id(),
            }),
        );
        self.surfaces.push(ProbeSurface {
            wl_output: output,
            name,
            layer,
            viewport,
            fractional,
            scale120: (info.scale_factor.max(1) as u32) * 120,
            logical: (0, 0),
            target: None,
            frames: 0,
            frames_window: 0,
            callbacks_window: 0,
            last_render: None,
            callback_pending: false,
            configures: 0,
        });
    }

    fn remove_where(&mut self, why: &str, pred: impl Fn(&ProbeSurface) -> bool) {
        let mut i = 0;
        while i < self.surfaces.len() {
            if pred(&self.surfaces[i]) {
                let mut s = self.surfaces.remove(i);
                let id = s.layer.wl_surface().id().protocol_id();
                // Release order: GPU swapchain first, then the Wayland objects.
                drop(s.target.take());
                if let Some(f) = s.fractional.take() {
                    f.destroy();
                }
                s.viewport.destroy();
                drop(s);
                self.ev.event(
                    "surface_released",
                    json!({ "reason": why, "surface_id": id }),
                );
            } else {
                i += 1;
            }
        }
    }

    /// (Re)configure the GPU target for surface `i` after a size or scale change.
    fn reconfigure(&mut self, i: usize) {
        if self.surfaces[i].logical.0 == 0 {
            return;
        }
        if self.gpu.is_none() && !self.gpu_failed {
            let s = &self.surfaces[i];
            let display = NonNull::new(self.conn.backend().display_ptr().cast());
            let surf = NonNull::new(s.layer.wl_surface().id().as_ptr().cast());
            let ev = &self.ev;
            let mut report = |name: &str, v: serde_json::Value| ev.event(name, v);
            let res = match (display, surf) {
                // SAFETY: both pointers come from the live connection and surface. The
                // target is dropped before the surface (see remove_where), and the GPU
                // is dropped before the connection.
                (Some(d), Some(su)) => unsafe { Gpu::new(d, su, &self.args.adapter, &mut report) },
                _ => Err("null wayland pointer".into()),
            };
            match res {
                Ok((gpu, target)) => {
                    self.surfaces[i].target = Some(target);
                    self.gpu = Some(gpu);
                }
                Err(e) => {
                    self.gpu_failed = true;
                    self.ev.event("gpu_init_failed", json!({ "error": e }));
                    self.exit = Some(3);
                    return;
                }
            }
        }
        let Some(gpu) = self.gpu.as_ref() else { return };
        let s = &mut self.surfaces[i];
        if s.target.is_none() {
            let surf = NonNull::new(s.layer.wl_surface().id().as_ptr().cast());
            // SAFETY: as above.
            let res = match surf {
                Some(p) => unsafe { gpu.target(p) },
                None => Err("null surface pointer".to_owned()),
            };
            match res {
                Ok(t) => s.target = Some(t),
                Err(e) => {
                    self.ev
                        .event("gpu_target_failed", json!({ "output": s.name, "error": e }));
                    return;
                }
            }
        }
        let (bw, bh) = s.buffer_size();
        s.viewport
            .set_destination(s.logical.0 as i32, s.logical.1 as i32);
        let Some(t) = s.target.as_mut() else { return };
        t.hue = g1_gpu::hue_for(&s.name);
        let info = t.configure(gpu, bw, bh);
        self.ev.event(
            "swapchain_configured",
            json!({
                "output": s.name,
                "logical_width": s.logical.0,
                "logical_height": s.logical.1,
                "scale": s.scale120 as f64 / 120.0,
                "swapchain": info,
            }),
        );
        self.render(i);
    }

    fn render(&mut self, i: usize) {
        let fps = self.args.fps;
        let timer_pace = self.args.timer_pace;
        let t = self.start.elapsed().as_secs_f32();
        let qh = self.qh.clone();
        let Some(gpu) = self.gpu.as_ref() else { return };
        let s = &mut self.surfaces[i];
        let surface = s.layer.wl_surface().clone();
        if !timer_pace
            && fps > 0
            && let Some(last) = s.last_render
            && last.elapsed() < Duration::from_secs_f64(1.0 / f64::from(fps)) * 9 / 10
        {
            // Too early for the cap: wait for the next frame callback.
            surface.frame(&qh, surface.clone());
            surface.commit();
            s.callback_pending = true;
            return;
        }
        let (bw, bh) = s.buffer_size();
        let Some(target) = s.target.as_mut() else {
            return;
        };
        // Double-buffered state must precede present, which commits.
        if !timer_pace {
            surface.frame(&qh, surface.clone());
            s.callback_pending = true;
        }
        match target.render(gpu, t, s.frames) {
            FrameResult::Presented => {
                s.frames += 1;
                s.frames_window += 1;
                s.last_render = Some(Instant::now());
            }
            FrameResult::Reconfigure(why) => {
                self.ev.event(
                    "swapchain_outdated",
                    json!({ "output": s.name, "why": why }),
                );
                target.configure(gpu, bw, bh);
                surface.commit();
            }
            FrameResult::Skipped(why) => {
                self.ev
                    .event("frame_skipped", json!({ "output": s.name, "why": why }));
                surface.commit();
            }
            FrameResult::Lost => {
                self.ev.event(
                    "gpu_lost",
                    json!({ "output": s.name, "reason": gpu.lost_reason() }),
                );
                self.exit = Some(4);
            }
        }
    }

    fn tick(&mut self) {
        for s in &mut self.surfaces {
            let (bw, bh) = s.buffer_size();
            self.ev.event(
                "fps",
                json!({
                    "output": s.name,
                    "frames_last_second": s.frames_window,
                    "frame_callbacks_last_second": s.callbacks_window,
                    "frames_total": s.frames,
                    "logical": [s.logical.0, s.logical.1],
                    "buffer": [bw, bh],
                    "scale": s.scale120 as f64 / 120.0,
                    "scene_time_s": self.start.elapsed().as_secs_f64(),
                }),
            );
            s.frames_window = 0;
            s.callbacks_window = 0;
        }
    }
}

impl CompositorHandler for Probe {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        if let Some(i) = self
            .surfaces
            .iter()
            .position(|s| s.layer.wl_surface() == surface)
        {
            self.ev.event(
                "integer_scale",
                json!({ "output": self.surfaces[i].name, "factor": factor }),
            );
            if self.surfaces[i].fractional.is_none() {
                self.surfaces[i].scale120 = factor.max(1) as u32 * 120;
                self.reconfigure(i);
            }
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        t: wl_output::Transform,
    ) {
        self.ev.event(
            "preferred_transform",
            json!({ "surface_id": surface.id().protocol_id(), "transform": format!("{t:?}") }),
        );
    }

    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if let Some(i) = self
            .surfaces
            .iter()
            .position(|s| s.layer.wl_surface() == surface)
        {
            self.surfaces[i].callback_pending = false;
            self.surfaces[i].callbacks_window += 1;
            if self.exit.is_none() && !self.args.timer_pace {
                self.render(i);
            }
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Probe {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_output(output);
    }
    fn update_output(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if let Some(info) = self.outputs.info(&output) {
            self.ev
                .event("output_updated", json!({ "output": output_json(&info) }));
        }
    }
    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        let name = self.outputs.info(&output).and_then(|i| i.name);
        self.ev.event("output_removed", json!({ "output": name }));
        self.remove_where("output_removed", |s| s.wl_output == output);
    }
}

impl LayerShellHandler for Probe {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.ev.event(
            "layer_closed",
            json!({ "surface_id": layer.wl_surface().id().protocol_id() }),
        );
        let id = layer.wl_surface().id();
        self.remove_where("layer_closed", |s| s.layer.wl_surface().id() == id);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        serial: u32,
    ) {
        let Some(i) = self.surfaces.iter().position(|s| &s.layer == layer) else {
            return;
        };
        let info = self.outputs.info(&self.surfaces[i].wl_output);
        let s = &mut self.surfaces[i];
        s.configures += 1;
        s.logical = cfg.new_size;
        if (s.logical.0 == 0 || s.logical.1 == 0)
            && let Some((w, h)) = info.as_ref().and_then(|i| i.logical_size)
        {
            s.logical = (w as u32, h as u32);
        }
        self.ev.event(
            "configure",
            json!({
                "output": s.name,
                "serial": serial,
                "count": s.configures,
                "logical_width": s.logical.0,
                "logical_height": s.logical.1,
                "output_info": info.as_ref().map(output_json),
            }),
        );
        // COSMIC 1.12 was observed not to send a new preferred_scale after an
        // output scale change (G1 phase 1). Derive the scale from the current mode
        // and the logical size, and use it when it disagrees with the last
        // preferred_scale. Logged, so the evidence shows which source was used.
        if let Some(derived) = info.as_ref().and_then(|o| derived_scale120(o, s.logical))
            && derived != s.scale120
        {
            self.ev.event(
                "scale_mismatch",
                json!({
                    "output": s.name,
                    "preferred_scale": s.scale120 as f64 / 120.0,
                    "derived_scale": derived as f64 / 120.0,
                    "used": "derived",
                }),
            );
            s.scale120 = derived;
        }
        self.reconfigure(i);
    }
}

/// Scale in 1/120 units from the current mode size over the logical size.
fn derived_scale120(info: &OutputInfo, logical: (u32, u32)) -> Option<u32> {
    let mode = info.modes.iter().find(|m| m.current)?;
    let rotated = matches!(
        info.transform,
        wl_output::Transform::_90
            | wl_output::Transform::_270
            | wl_output::Transform::Flipped90
            | wl_output::Transform::Flipped270
    );
    scale120_from(mode.dimensions, rotated, logical.0)
}

/// Pure part of [`derived_scale120`]: the mode width (height when rotated by
/// 90 or 270 degrees) over the logical width, in 1/120 units.
fn scale120_from(mode: (i32, i32), rotated: bool, logical_width: u32) -> Option<u32> {
    let physical = if rotated { mode.1 } else { mode.0 };
    if logical_width == 0 || physical <= 0 {
        return None;
    }
    Some((f64::from(physical) / f64::from(logical_width) * 120.0).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::scale120_from;

    #[test]
    fn scale_from_mode_and_logical_size() {
        // Values observed on DP-1 in G1 phase 1.
        assert_eq!(scale120_from((3440, 1440), false, 3440), Some(120));
        assert_eq!(scale120_from((3440, 1440), false, 2752), Some(150)); // 1.25
        assert_eq!(scale120_from((3440, 1440), false, 2293), Some(180)); // 1.5
        assert_eq!(scale120_from((3440, 1440), true, 1440), Some(120)); // rotate90
        assert_eq!(scale120_from((3440, 1440), false, 0), None);
        assert_eq!(scale120_from((0, 0), false, 100), None);
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, Weak<wl_surface::WlSurface>> for Probe {
    fn event(
        state: &mut Probe,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        surface: &Weak<wl_surface::WlSurface>,
        _: &Connection,
        _: &QueueHandle<Probe>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Ok(surface) = surface.upgrade()
            && let Some(i) = state
                .surfaces
                .iter()
                .position(|s| s.layer.wl_surface() == &surface)
        {
            state.ev.event(
                "preferred_scale",
                json!({ "output": state.surfaces[i].name, "scale_120": scale, "scale": scale as f64 / 120.0 }),
            );
            if state.surfaces[i].scale120 != scale {
                state.surfaces[i].scale120 = scale;
                state.reconfigure(i);
            }
        }
    }
}

impl ProvidesRegistryState for Probe {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_compositor!(Probe);
delegate_output!(Probe);
delegate_layer!(Probe);
delegate_registry!(Probe);
delegate_noop!(Probe: wp_viewporter::WpViewporter);
delegate_noop!(Probe: wp_viewport::WpViewport);
delegate_noop!(Probe: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);

fn run(ev: Evidence, args: Args) -> i32 {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            ev.event("wayland_connect_failed", json!({ "error": e.to_string() }));
            return 2;
        }
    };
    let (globals, queue) = match registry_queue_init(&conn) {
        Ok(x) => x,
        Err(e) => {
            ev.event("registry_failed", json!({ "error": e.to_string() }));
            return 2;
        }
    };
    let qh = queue.handle();
    let mut event_loop: EventLoop<Probe> = EventLoop::try_new().expect("event loop");
    let handle: LoopHandle<Probe> = event_loop.handle();
    if WaylandSource::new(conn.clone(), queue)
        .insert(handle.clone())
        .is_err()
    {
        ev.event("event_loop_failed", json!({}));
        return 2;
    }
    let bound: Vec<String> = globals
        .contents()
        .clone_list()
        .into_iter()
        .map(|g| format!("{}@{}", g.interface, g.version))
        .collect();
    let (Ok(compositor), Ok(layer_shell), Ok(viewporter)) = (
        CompositorState::bind(&globals, &qh),
        LayerShell::bind(&globals, &qh),
        globals.bind::<wp_viewporter::WpViewporter, _, _>(&qh, 1..=1, ()),
    ) else {
        ev.event("missing_globals", json!({ "advertised": bound }));
        return 2;
    };
    let fractional_mgr = globals.bind(&qh, 1..=1, ()).ok();
    ev.event(
        "globals",
        json!({
            "advertised_count": bound.len(),
            "bound": ["wl_compositor", "zwlr_layer_shell_v1", "wp_viewporter", "wp_fractional_scale_manager_v1 (if advertised)", "wl_output", "zxdg_output_manager_v1"],
            "seat_bound": false,
            "session_lock_layer_bound": false,
            "fractional_scale": fractional_mgr.is_some(),
        }),
    );

    let duration = args.duration;
    let mut probe = Probe {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        viewporter,
        fractional_mgr,
        conn: conn.clone(),
        qh,
        args,
        ev,
        gpu: None,
        gpu_failed: false,
        surfaces: Vec::new(),
        start: Instant::now(),
        exit: None,
    };

    let stop = Arc::new(AtomicBool::new(false));
    let signal = Arc::new(AtomicI32::new(0));
    for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        let stop = stop.clone();
        let signal = signal.clone();
        // SAFETY: the handler only stores to atomics, which is async-signal-safe.
        let _ = unsafe {
            signal_hook::low_level::register(sig, move || {
                signal.store(sig, Ordering::SeqCst);
                stop.store(true, Ordering::SeqCst);
            })
        };
    }

    if probe.args.timer_pace {
        let period = Duration::from_secs_f64(1.0 / f64::from(probe.args.fps.max(1)));
        let period = if probe.args.fps == 0 {
            Duration::from_secs_f64(1.0 / 30.0)
        } else {
            period
        };
        let _ = handle.insert_source(Timer::from_duration(period), move |_, _, p: &mut Probe| {
            if p.exit.is_none() {
                for i in 0..p.surfaces.len() {
                    p.render(i);
                }
            }
            TimeoutAction::ToDuration(period)
        });
    }

    let mut ticks = 0u32;
    let _ = handle.insert_source(
        Timer::from_duration(Duration::from_millis(100)),
        move |_, _, p: &mut Probe| {
            ticks += 1;
            if ticks.is_multiple_of(10) {
                p.tick();
            }
            if stop.load(Ordering::SeqCst) && p.exit.is_none() {
                p.ev.event("signal", json!({ "signal": signal.load(Ordering::SeqCst) }));
                p.exit = Some(0);
            }
            if duration > 0
                && p.start.elapsed() >= Duration::from_secs(duration)
                && p.exit.is_none()
            {
                p.ev.event("duration_elapsed", json!({ "seconds": duration }));
                p.exit = Some(0);
            }
            TimeoutAction::ToDuration(Duration::from_millis(100))
        },
    );

    loop {
        if let Err(e) = event_loop.dispatch(Duration::from_millis(50), &mut probe) {
            let proto = probe.conn.protocol_error().map(|p| {
                json!({ "code": p.code, "object_id": p.object_id, "interface": p.object_interface, "message": p.message })
            });
            probe.ev.event(
                "wayland_error",
                json!({ "error": e.to_string(), "protocol_error": proto }),
            );
            probe.exit = Some(5);
        }
        if let Some(code) = probe.exit {
            probe.tick();
            probe.remove_where("exit", |_| true);
            drop(probe.gpu.take());
            let _ = probe.conn.flush();
            let proto = probe.conn.protocol_error().map(|p| p.message);
            probe
                .ev
                .event("exit", json!({ "code": code, "protocol_error": proto }));
            return code;
        }
    }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("g1-layer-probe: {e}");
            std::process::exit(64);
        }
    };
    let ev = Evidence::open(
        "g1-layer-probe",
        json!({
            "layer": format!("{:?}", args.layer),
            "output": args.output,
            "adapter": format!("{:?}", args.adapter),
            "fps": args.fps,
            "duration_s": args.duration,
            "pace": if args.timer_pace { "timer" } else { "callback" },
        }),
    );
    let code = run(ev, args);
    std::process::exit(code);
}
