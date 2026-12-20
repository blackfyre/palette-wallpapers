//! Scene time and palette evaluation (handover FR-03, §3.2; gate G3).
//! Each test names the scenario in `openspec/changes/add-scene-core-reference/specs/scene-timeline/spec.md`.

use std::time::Duration;

use scene_core::colour::srgb_to_linear;
use scene_core::manifest::{Cycle, Direction, Interpolation};
use scene_core::palette::{cycle_phase, evaluate_srgb};
use scene_core::{PlaybackMode, SceneClock, SceneTime, Speed};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn speed(factor: f64) -> Speed {
    Speed::from_factor(factor).unwrap()
}

// ---------------------------------------------------------------- clock

#[test]
fn invalid_speed_is_rejected_and_bounds_are_accepted() {
    assert_eq!(Speed::from_factor(1.1), None);
    assert_eq!(Speed::from_factor(0.0), None);
    assert_eq!(Speed::from_factor(4.25), None);
    assert_eq!(Speed::from_factor(f64::NAN), None);
    assert_eq!(Speed::from_factor(4.0).map(Speed::quarters), Some(16));
    assert_eq!(Speed::from_factor(0.25).map(Speed::quarters), Some(1));
    assert_eq!(Speed::from_quarters(17), None);
}

#[test]
fn default_speed_is_one() {
    assert_eq!(Speed::default().factor(), 1.0);
}

#[test]
fn speed_change_keeps_phase_and_changes_rate() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(1_000));
    assert_eq!(clock.time(ms(11_000)), SceneTime::from_millis(10_000));
    clock.set_speed(speed(2.0), ms(11_000));
    assert_eq!(clock.time(ms(11_000)), SceneTime::from_millis(10_000));
    assert_eq!(clock.time(ms(11_001)), SceneTime::from_millis(10_002));
    assert_eq!(clock.time(ms(12_000)), SceneTime::from_millis(12_000));
}

#[test]
fn quarter_speed_is_exact() {
    let clock = SceneClock::new(PlaybackMode::Playing, speed(0.25), ms(0));
    assert_eq!(clock.time(ms(4)), SceneTime::from_millis(1));
    assert_eq!(
        clock.time(Duration::from_nanos(3)),
        SceneTime::from_nanos(0)
    );
}

#[test]
fn clock_ignores_wall_clock_and_never_goes_backwards() {
    // The clock reads no clock: only the monotonic `now` passed in. A wall-clock
    // change does not reach it, and even a smaller `now` cannot move it back.
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    assert_eq!(clock.present(ms(5_000)), SceneTime::from_millis(5_000));
    assert_eq!(clock.present(ms(1_000)), SceneTime::from_millis(5_000));
    assert_eq!(clock.present(ms(5_001)), SceneTime::from_millis(5_001));
}

#[test]
fn resume_after_long_pause_continues_at_the_paused_time() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    assert_eq!(clock.present(ms(5_000)), SceneTime::from_millis(5_000));
    clock.set_mode(PlaybackMode::Paused, ms(5_000));
    assert_eq!(clock.time(ms(605_000)), SceneTime::from_millis(5_000));
    clock.set_mode(PlaybackMode::Playing, ms(605_000));
    assert_eq!(clock.present(ms(605_000)), SceneTime::from_millis(5_000));
    assert_eq!(clock.present(ms(605_040)), SceneTime::from_millis(5_040));
}

#[test]
fn pause_freezes_the_last_presented_time() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(4_990));
    // Paused 30 ms after the last presented frame: no jump on resume.
    clock.set_mode(PlaybackMode::Paused, ms(5_020));
    assert_eq!(clock.time(ms(9_000)), SceneTime::from_millis(4_990));
}

#[test]
fn static_shows_poster_and_static_to_playing_starts_at_zero() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(3_000));
    clock.set_mode(PlaybackMode::Static, ms(3_000));
    assert_eq!(clock.time(ms(10_000)), SceneTime::ZERO);
    assert!(!clock.is_advancing());
    clock.set_mode(PlaybackMode::Playing, ms(10_000));
    assert_eq!(clock.time(ms(10_000)), SceneTime::ZERO);
    assert_eq!(clock.time(ms(10_500)), SceneTime::from_millis(500));
}

#[test]
fn paused_to_static_resets_to_poster() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(4_000));
    clock.set_mode(PlaybackMode::Paused, ms(4_000));
    clock.set_mode(PlaybackMode::Static, ms(5_000));
    assert_eq!(clock.time(ms(5_000)), SceneTime::ZERO);
    clock.set_mode(PlaybackMode::Paused, ms(6_000));
    assert_eq!(clock.time(ms(9_000)), SceneTime::ZERO);
}

#[test]
fn identical_reselection_does_not_reset() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(7_000));
    clock.apply(PlaybackMode::Playing, Speed::default(), ms(7_000));
    assert_eq!(clock.time(ms(7_000)), SceneTime::from_millis(7_000));
    assert_eq!(clock.time(ms(7_100)), SceneTime::from_millis(7_100));
}

#[test]
fn different_source_restarts_at_zero() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(7_000));
    clock.restart(ms(7_000));
    assert_eq!(clock.time(ms(7_000)), SceneTime::ZERO);
}

#[test]
fn suspend_freezes_without_accumulating_and_keeps_mode() {
    let mut clock = SceneClock::new(PlaybackMode::Playing, Speed::default(), ms(0));
    clock.present(ms(3_000));
    clock.suspend(ms(3_000));
    assert_eq!(clock.time(ms(3_603_000)), SceneTime::from_millis(3_000));
    assert_eq!(clock.mode(), PlaybackMode::Playing);
    assert!(!clock.is_advancing());
    clock.unsuspend(ms(3_603_000));
    assert_eq!(clock.time(ms(3_603_000)), SceneTime::from_millis(3_000));
    assert_eq!(clock.time(ms(3_603_250)), SceneTime::from_millis(3_250));
}

#[test]
fn restart_with_persisted_pause_shows_zero_until_resumed() {
    let mut clock = SceneClock::new(PlaybackMode::Paused, Speed::default(), ms(50_000));
    assert_eq!(clock.time(ms(90_000)), SceneTime::ZERO);
    clock.set_mode(PlaybackMode::Playing, ms(90_000));
    assert_eq!(clock.time(ms(90_200)), SceneTime::from_millis(200));
}

// ---------------------------------------------------------------- palette

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn cycle(
    first: u8,
    last: u8,
    step_ms: u32,
    direction: Direction,
    interpolation: Interpolation,
) -> Cycle {
    Cycle {
        first,
        last,
        step_ms,
        direction,
        interpolation,
    }
}

#[test]
fn forward_reverse_and_wrap_fixture() {
    let source = [RED, GREEN, BLUE];
    let forward = [cycle(0, 2, 100, Direction::Forward, Interpolation::Step)];
    let reverse = [cycle(0, 2, 100, Direction::Reverse, Interpolation::Step)];
    let at = SceneTime::from_millis;
    assert_eq!(evaluate_srgb(&source, &forward, at(0)), source);
    assert_eq!(
        evaluate_srgb(&source, &forward, at(100)),
        [BLUE, RED, GREEN]
    );
    assert_eq!(
        evaluate_srgb(&source, &reverse, at(100)),
        [GREEN, BLUE, RED]
    );
    assert_eq!(evaluate_srgb(&source, &forward, at(300)), source);
    assert_eq!(evaluate_srgb(&source, &reverse, at(300)), source);
    // Step interpolation holds the colour for the whole step.
    assert_eq!(
        evaluate_srgb(&source, &forward, at(199)),
        [BLUE, RED, GREEN]
    );
}

#[test]
fn long_runtime_matches_reduced_time() {
    let source = [RED, GREEN, BLUE];
    let cycles = [cycle(0, 2, 70, Direction::Forward, Interpolation::Smooth)];
    let t = 1_000_000_000_000u64;
    let reduced = t % (3 * 70);
    assert_eq!(
        evaluate_srgb(&source, &cycles, SceneTime::from_millis(t)),
        evaluate_srgb(&source, &cycles, SceneTime::from_millis(reduced))
    );
    let phase = cycle_phase(&cycles[0], SceneTime::from_millis(t));
    assert_eq!(u64::from(phase.k_mod_n), (t / 70) % 3);
}

#[test]
fn smooth_half_step_is_the_linear_midpoint() {
    let black = [0, 0, 0, 255];
    let white = [255, 255, 255, 255];
    let source = [black, white];
    let cycles = [cycle(0, 1, 100, Direction::Forward, Interpolation::Smooth)];
    let evaluated = evaluate_srgb(&source, &cycles, SceneTime::from_millis(50));
    // Entry 0 shows black blending toward white at f = 0.5: linear 0.5, sRGB 188, not 128.
    assert_eq!(evaluated[1], [188, 188, 188, 255]);
    assert_eq!(evaluated[0], [188, 188, 188, 255]);
    assert!((srgb_to_linear(188) - 0.5).abs() < 0.003);
}

#[test]
fn alpha_is_never_changed() {
    // A translucent entry outside the cycle keeps its colour and alpha.
    let source = [RED, GREEN, BLUE, [10, 20, 30, 40]];
    let cycles = [cycle(0, 2, 100, Direction::Forward, Interpolation::Smooth)];
    for t in [0, 50, 150, 299] {
        let evaluated = evaluate_srgb(&source, &cycles, SceneTime::from_millis(t));
        assert_eq!(evaluated[3], [10, 20, 30, 40]);
        assert!(evaluated[..3].iter().all(|entry| entry[3] == 255));
    }
}

#[test]
fn two_cycles_with_different_steps() {
    let a = cycle(0, 7, 125, Direction::Forward, Interpolation::Smooth);
    let b = cycle(8, 15, 400, Direction::Forward, Interpolation::Step);
    let t = SceneTime::from_millis(400);
    let phase_a = cycle_phase(&a, t);
    assert_eq!(phase_a.k, 3);
    assert!((phase_a.f - 0.2).abs() < 1e-6);
    assert_eq!(cycle_phase(&b, t).k, 1);
    assert_eq!(cycle_phase(&b, t).f, 0.0);
}

#[test]
fn non_cycling_index_never_changes() {
    let source: Vec<[u8; 4]> = (0..16u8).map(|level| [level * 10, 0, 0, 255]).collect();
    let cycles = [cycle(0, 7, 50, Direction::Reverse, Interpolation::Smooth)];
    for t in (0..2_000).step_by(37) {
        let evaluated = evaluate_srgb(&source, &cycles, SceneTime::from_millis(t));
        assert_eq!(evaluated[10], source[10]);
        assert_eq!(&evaluated[8..], &source[8..]);
    }
}

#[test]
fn duplicate_colours_move_as_separate_entries() {
    // Entries 1 and 2 share a colour; after one step they sit at 2 and 3.
    let source = [RED, GREEN, GREEN, BLUE];
    let cycles = [cycle(0, 3, 100, Direction::Forward, Interpolation::Step)];
    let evaluated = evaluate_srgb(&source, &cycles, SceneTime::from_millis(100));
    assert_eq!(evaluated, [BLUE, RED, GREEN, GREEN]);
}
