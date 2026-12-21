//! Frame scheduling against a simulated compositor (tasks 4.1 to 4.3; G6).
//!
//! The compositor answers frame requests on the next 60 Hz refresh while the
//! output is visible. While the session is locked it answers at most once per
//! 995 ms, as cosmic-comp 1.12 does for a Background layer surface that it
//! does not render. While it stalls, it answers nothing.

use std::time::Duration;

use gpu_renderer::{Action, ContentTimeline, FrameCap, FrameScheduler, FrameToken, Hold};
use scene_core::apng::ApngTimeline;
use scene_core::manifest::{Cycle, Direction, Interpolation};
use scene_core::{PlaybackMode, SceneTime, Speed};

const REFRESH: Duration = Duration::from_nanos(16_666_667);
const THROTTLE: Duration = Duration::from_millis(995);

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// The first refresh strictly after `at`.
fn next_refresh(at: Duration) -> Duration {
    next_refresh_of(REFRESH, at)
}

fn next_refresh_of(refresh: Duration, at: Duration) -> Duration {
    let refresh = refresh.as_nanos();
    Duration::from_nanos(u64::try_from((at.as_nanos() / refresh + 1) * refresh).unwrap())
}

type Compositor = Box<dyn Fn(Duration) -> Option<Duration>>;

fn visible() -> Compositor {
    Box::new(|committed| Some(next_refresh(committed)))
}

/// Visible at another refresh period.
fn visible_at(refresh: Duration) -> Compositor {
    Box::new(move |committed| Some(next_refresh_of(refresh, committed)))
}

/// Locked from `from` until `until`: the surface is not rendered.
fn locked(from: Duration, until: Duration) -> Compositor {
    Box::new(move |committed| {
        let answer = next_refresh(committed);
        if answer < from || committed >= until {
            Some(answer)
        } else if committed + THROTTLE < until {
            Some(committed + THROTTLE)
        } else {
            Some(next_refresh(until))
        }
    })
}

/// No answers at all from `from` until `until`.
fn stalled(from: Duration, until: Duration) -> Compositor {
    Box::new(move |committed| {
        let answer = next_refresh(committed);
        if answer < from || committed >= until {
            Some(answer)
        } else {
            Some(next_refresh(until))
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Present {
    at: Duration,
    time: SceneTime,
    due: bool,
}

struct Output {
    scheduler: FrameScheduler,
    compositor: Compositor,
    /// Every render fails, so no frame request is committed.
    failing: bool,
    /// How late the event loop's timer fires after a requested wake-up.
    timer_slack: Duration,
    pending: Option<(FrameToken, Duration)>,
    wake: Option<Duration>,
    presents: Vec<Present>,
    probes: Vec<Duration>,
    max_pending: u32,
}

impl Output {
    fn new(scheduler: FrameScheduler) -> Output {
        Output {
            scheduler,
            compositor: visible(),
            failing: false,
            timer_slack: Duration::ZERO,
            pending: None,
            wake: Some(Duration::ZERO),
            presents: Vec::new(),
            probes: Vec::new(),
            max_pending: 0,
        }
    }

    fn with(mut self, compositor: Compositor) -> Output {
        self.compositor = compositor;
        self
    }

    fn step(&mut self, now: Duration) {
        if let Some((token, answer)) = self.pending
            && answer <= now
        {
            self.pending = None;
            self.scheduler.frame_done(token, answer);
        }
        let decision = self.scheduler.poll(now);
        self.wake = decision.wake;
        let token = match decision.action {
            Action::Present { time, token, due } => {
                if self.failing {
                    self.scheduler.frame_failed(token);
                    None
                } else {
                    self.presents.push(Present { at: now, time, due });
                    Some(token)
                }
            }
            Action::Probe { token } => {
                self.probes.push(now);
                Some(token)
            }
            Action::Idle => None,
        };
        if let Some(token) = token {
            self.pending = (self.compositor)(now).map(|answer| (token, answer));
        }
        self.max_pending = self.max_pending.max(self.scheduler.pending_frames());
    }

    fn next_event(&self) -> Option<Duration> {
        [
            self.wake.map(|wake| wake + self.timer_slack),
            self.pending.map(|(_, answer)| answer),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn presents_between(&self, from: Duration, until: Duration) -> Vec<Present> {
        self.presents
            .iter()
            .copied()
            .filter(|present| present.at >= from && present.at < until)
            .collect()
    }
}

/// Runs all outputs on one event loop from `from` until just before `until`.
fn run(outputs: &mut [&mut Output], from: Duration, until: Duration) {
    let mut now = from;
    loop {
        for output in outputs.iter_mut() {
            output.step(now);
        }
        let next = outputs
            .iter()
            .filter_map(|output| output.next_event())
            .min();
        match next {
            Some(next) if next < until => now = next.max(now),
            _ => break,
        }
    }
}

fn run_one(output: &mut Output, from: Duration, until: Duration) {
    run(&mut [output], from, until);
}

fn cycle(step_ms: u32, interpolation: Interpolation) -> Cycle {
    Cycle {
        first: 0,
        last: 15,
        step_ms,
        direction: Direction::Forward,
        interpolation,
    }
}

fn scheduler(content: ContentTimeline, cap: FrameCap, now: Duration) -> FrameScheduler {
    FrameScheduler::new(content, PlaybackMode::Playing, Speed::NORMAL, cap, now)
}

fn stepped(step_ms: u32) -> ContentTimeline {
    ContentTimeline::new(&[cycle(step_ms, Interpolation::Step)], [])
}

fn smooth() -> ContentTimeline {
    ContentTimeline::new(&[cycle(400, Interpolation::Smooth)], [])
}

#[test]
fn a_400_ms_step_at_30_fps_presents_two_and_a_half_frames_per_second() {
    let mut output = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut output, Duration::ZERO, secs(10));
    let due: Vec<Present> = output.presents.iter().copied().filter(|p| p.due).collect();
    // 400 ms to 9,600 ms: 24 due frames in 10 s, plus the first frame.
    assert_eq!(due.len(), 24);
    assert_eq!(output.presents.len(), 25);
    for (k, present) in output.presents.iter().enumerate() {
        let k = k as u64;
        assert_eq!(present.time, SceneTime::from_millis(400 * k));
        assert_eq!(present.at, ms(400 * k));
    }
    let counters = output.scheduler.counters();
    assert_eq!(counters.due_frames, 24);
    assert_eq!(counters.missed_deadlines, 0);
    assert_eq!(output.max_pending, 1);
}

#[test]
fn a_smooth_cycle_at_a_15_fps_cap_on_a_60_hz_output() {
    let mut output = Output::new(scheduler(smooth(), FrameCap::Fps15, Duration::ZERO));
    run_one(&mut output, Duration::ZERO, secs(10));
    let count = output.presents.len();
    assert!((149..=150).contains(&count), "{count} frames in 10 s");
    for pair in output.presents.windows(2) {
        assert!(pair[1].at - pair[0].at >= FrameCap::Fps15.interval());
    }
    for second in 0..10 {
        let frames = output
            .presents_between(secs(second), secs(second + 1))
            .len();
        assert!(frames <= 15, "{frames} frames in second {second}");
    }
    let counters = output.scheduler.counters();
    assert_eq!(counters.missed_deadlines, 0);
    assert!(counters.scheduled_frames - counters.due_frames <= 1);
}

#[test]
fn smooth_frames_are_not_missed_on_a_late_timer_or_a_slower_refresh() {
    // The timer fires 2 µs late.
    let mut late = Output::new(scheduler(smooth(), FrameCap::Fps15, Duration::ZERO));
    late.timer_slack = Duration::from_micros(2);
    run_one(&mut late, Duration::ZERO, secs(10));
    let counters = late.scheduler.counters();
    assert!(counters.due_frames >= 140);
    assert_eq!(counters.missed_deadlines, 0);
    assert!(counters.max_lateness <= Duration::from_micros(2));

    // A 60 FPS cap on a 59.94 Hz output: readiness, not the cap, sets the pace.
    let mut slow = Output::new(scheduler(smooth(), FrameCap::Fps60, Duration::ZERO))
        .with(visible_at(Duration::from_nanos(16_683_350)));
    run_one(&mut slow, Duration::ZERO, secs(10));
    let counters = slow.scheduler.counters();
    assert!(counters.due_frames >= 590);
    assert_eq!(counters.missed_deadlines, 0);
    assert!(counters.scheduled_frames - counters.due_frames <= 1);
}

#[test]
fn a_stalled_compositor_keeps_one_frame_pending_and_replays_nothing() {
    let mut output = Output::new(scheduler(smooth(), FrameCap::Fps30, Duration::ZERO))
        .with(stalled(secs(2), secs(12)));
    run_one(&mut output, Duration::ZERO, secs(14));
    assert_eq!(output.max_pending, 1);
    // The frame committed as the stall begins is the last one until it ends.
    let before = output.presents_between(Duration::ZERO, ms(2_034));
    let last_before = *before.last().unwrap();
    assert!(last_before.at >= secs(2));
    assert!(output.presents_between(ms(2_034), secs(12)).is_empty());
    // No backlog: the second after the stall stays within the cap.
    let after = output.presents_between(secs(12), secs(13));
    assert!(after.len() <= 30, "{} frames after the stall", after.len());
    // The stall counts as hidden, so scene time did not run on unseen.
    let first_after = after[0];
    assert!(first_after.time > last_before.time);
    assert!(first_after.time.as_millis() - last_before.time.as_millis() < 100);
    assert_eq!(output.scheduler.counters().hidden_transitions, 1);
}

#[test]
fn a_paused_output_has_no_scheduled_redraws_for_60_seconds() {
    let mut output = Output::new(scheduler(smooth(), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut output, Duration::ZERO, secs(1));
    let before = output.scheduler.counters();
    output
        .scheduler
        .set_playback(PlaybackMode::Paused, Speed::NORMAL, secs(1));
    run_one(&mut output, secs(1), secs(61));
    let after = output.scheduler.counters();
    assert_eq!(after.scheduled_frames, before.scheduled_frames);
    assert_eq!(after.due_frames, before.due_frames);
    // The configuration change may cause one fresh frame.
    assert!(after.refresh_frames - before.refresh_frames <= 1);
    assert!(output.presents_between(secs(1), secs(61)).len() <= 1);
}

#[test]
fn a_static_scene_and_the_static_mode_present_once() {
    let mut still = Output::new(scheduler(
        ContentTimeline::default(),
        FrameCap::Fps60,
        Duration::ZERO,
    ));
    run_one(&mut still, Duration::ZERO, secs(60));
    assert_eq!(still.presents.len(), 1);
    assert_eq!(still.scheduler.counters().scheduled_frames, 0);

    let mut poster = Output::new(FrameScheduler::new(
        smooth(),
        PlaybackMode::Static,
        Speed::NORMAL,
        FrameCap::Fps60,
        Duration::ZERO,
    ));
    run_one(&mut poster, Duration::ZERO, secs(60));
    assert_eq!(poster.presents.len(), 1);
    assert_eq!(poster.presents[0].time, SceneTime::ZERO);
}

#[test]
fn held_outputs_present_nothing_and_continue_without_a_jump() {
    for hold in [
        Hold::Unmapped,
        Hold::Disconnected,
        Hold::Sleeping,
        Hold::Suspended,
    ] {
        let mut output = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
        run_one(&mut output, Duration::ZERO, ms(1_100));
        output.scheduler.set_hold(hold, true, ms(1_100));
        let counters = output.scheduler.counters();
        run_one(&mut output, ms(1_100), secs(61));
        assert!(
            output.presents_between(ms(1_100), secs(61)).is_empty(),
            "{hold:?}"
        );
        assert!(output.probes.is_empty(), "{hold:?}");
        assert_eq!(output.scheduler.counters(), counters, "{hold:?}");
        // Time stopped at the last presented frame.
        assert_eq!(
            output.scheduler.clock().time(secs(61)),
            SceneTime::from_millis(800),
            "{hold:?}"
        );
        // Released: one fresh frame at the frozen phase, then animation.
        output.scheduler.set_hold(hold, false, secs(61));
        run_one(&mut output, secs(61), secs(62));
        let after = output.presents_between(secs(61), secs(62));
        assert_eq!(after[0].time, SceneTime::from_millis(800), "{hold:?}");
        assert_eq!(after[1].time, SceneTime::from_millis(1_200), "{hold:?}");
    }
}

#[test]
fn a_locked_session_stops_presenting_and_resumes_from_the_frozen_time() {
    let lock = ms(12_200);
    let unlock = ms(72_200);
    let mut output = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO))
        .with(locked(lock, unlock));
    run_one(&mut output, Duration::ZERO, lock + secs(1));
    // The frame at 12,400 ms goes to the locked surface; its late callback
    // marks the output hidden.
    assert!(output.scheduler.is_hidden());
    let last = *output.presents.last().unwrap();
    assert_eq!(last.time, SceneTime::from_millis(12_400));
    let counters = output.scheduler.counters();

    run_one(&mut output, lock + secs(1), unlock);
    assert!(output.presents_between(lock + secs(1), unlock).is_empty());
    let during = output.scheduler.counters();
    assert_eq!(during.scheduled_frames, counters.scheduled_frames);
    assert_eq!(during.due_frames, counters.due_frames);
    assert!(during.probes >= 55, "{} probes", during.probes);

    run_one(&mut output, unlock, unlock + secs(3));
    assert!(!output.scheduler.is_hidden());
    let after = output.presents_between(unlock, unlock + secs(3));
    // Scene time continues from 12,400 ms: the next step boundary is next.
    assert_eq!(after[0].time, SceneTime::from_millis(12_800));
    assert_eq!(after[1].time, SceneTime::from_millis(13_200));
    assert_eq!(after[1].at - after[0].at, ms(400));
    assert_eq!(output.scheduler.counters().hidden_transitions, 1);
}

#[test]
fn sleeping_while_locked_does_not_present_behind_the_lock() {
    let lock = ms(1_100);
    let unlock = secs(30);
    let mut output = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO))
        .with(locked(lock, unlock));
    run_one(&mut output, Duration::ZERO, secs(3));
    assert!(output.scheduler.is_hidden());
    let presented = output.presents.len();
    output.scheduler.set_hold(Hold::Sleeping, true, secs(3));
    output.scheduler.set_hold(Hold::Sleeping, false, secs(10));
    run_one(&mut output, secs(3), unlock);
    assert_eq!(output.presents.len(), presented);
    assert_eq!(output.scheduler.counters().hidden_transitions, 1);
    // After the unlock, one fresh frame and then animation from 1,200 ms.
    run_one(&mut output, unlock, unlock + secs(2));
    let after = output.presents_between(unlock, unlock + secs(2));
    assert_eq!(after[0].time, SceneTime::from_millis(1_200));
    assert!(!after[0].due);
    assert_eq!(after[1].time, SceneTime::from_millis(1_600));
}

#[test]
fn reduced_motion_shows_the_poster_and_resumes_from_the_frozen_phase() {
    let mut output = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut output, Duration::ZERO, ms(4_010));
    assert_eq!(
        output.presents.last().unwrap().time,
        SceneTime::from_millis(4_000)
    );
    output.scheduler.set_reduced_motion(true, ms(4_010));
    run_one(&mut output, ms(4_010), secs(10));
    let poster = output.presents_between(ms(4_010), secs(10));
    assert_eq!(poster.len(), 1);
    assert_eq!(poster[0].time, SceneTime::ZERO);
    assert_eq!(output.scheduler.clock().mode(), PlaybackMode::Playing);

    output.scheduler.set_reduced_motion(false, secs(10));
    run_one(&mut output, secs(10), ms(10_500));
    let resumed = output.presents_between(secs(10), ms(10_500));
    assert_eq!(resumed[0].time, SceneTime::from_millis(4_000));
    assert_eq!(resumed[1].time, SceneTime::from_millis(4_400));
    assert_eq!(resumed[1].at, ms(10_400));
}

#[test]
fn apng_frames_present_at_their_boundaries() {
    // 100 ms, then 200 ms, looping.
    let apng = ApngTimeline::new(&[(1, 10), (1, 5)], 0);
    let content = ContentTimeline::new([], [&apng]);
    let mut output = Output::new(scheduler(content, FrameCap::Fps60, Duration::ZERO));
    run_one(&mut output, Duration::ZERO, secs(1));
    let times: Vec<u64> = output.presents.iter().map(|p| p.time.as_millis()).collect();
    assert_eq!(times, [0, 100, 300, 400, 600, 700, 900]);
}

#[test]
fn double_speed_halves_the_wall_interval() {
    let mut output = Output::new(FrameScheduler::new(
        stepped(400),
        PlaybackMode::Playing,
        Speed::from_quarters(8).unwrap(),
        FrameCap::Fps30,
        Duration::ZERO,
    ));
    run_one(&mut output, Duration::ZERO, secs(1));
    let at: Vec<Duration> = output.presents.iter().map(|p| p.at).collect();
    assert_eq!(at, [ms(0), ms(200), ms(400), ms(600), ms(800)]);
    assert_eq!(output.presents[4].time, SceneTime::from_millis(1_600));
}

#[test]
fn one_output_failing_does_not_delay_another() {
    let mut alone = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut alone, Duration::ZERO, secs(10));

    let mut healthy = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    // The other output's compositor stalls and every one of its renders fails.
    let mut failing = Output::new(scheduler(smooth(), FrameCap::Fps60, Duration::ZERO))
        .with(stalled(secs(1), secs(60)));
    failing.failing = true;
    run(&mut [&mut healthy, &mut failing], Duration::ZERO, secs(10));
    assert_eq!(healthy.presents, alone.presents);
    // Failed frames are retried no faster than the cap: 60 FPS for 10 s.
    let failed = failing.scheduler.counters().failed_frames;
    assert!((1..=601).contains(&failed), "{failed} failed frames");
}

#[test]
fn a_hotplugged_output_with_the_same_source_has_its_own_clock() {
    let mut alone = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut alone, Duration::ZERO, secs(10));

    let mut first = Output::new(scheduler(stepped(400), FrameCap::Fps30, Duration::ZERO));
    run_one(&mut first, Duration::ZERO, ms(5_050));
    // A second display connects at 5,050 ms and shows the same scene.
    let mut second = Output::new(scheduler(stepped(400), FrameCap::Fps30, ms(5_050)));
    run(&mut [&mut first, &mut second], ms(5_050), secs(10));
    assert_eq!(first.presents, alone.presents);
    assert_eq!(second.presents[0].time, SceneTime::ZERO);
    assert_eq!(second.presents[1].time, SceneTime::from_millis(400));
    assert_eq!(second.presents[1].at, ms(5_450));
}
