//! The library's single animated detail preview (FR-02, handover §4.4).
//!
//! At most one preview is open. Frames are polled no faster than 15 FPS, only while the
//! window is visible, with one request in flight; replies for an old preview or selection are
//! discarded. The preview ends on selection change, window close, reliable hide or when
//! another preview opens. The static poster shows whenever no animation runs, so a missing
//! capability or a failure is a legitimate still state, never a misleading playing indicator.

use std::time::Duration;

use ipc_contract::ids::{PreviewId, WallpaperId};
use ipc_contract::responses::Wallpaper;
use ipc_contract::values::{AssetType, Availability};
use ipc_contract::wire::Frame;

/// Poll interval: 15 FPS.
pub const FRAME_INTERVAL: Duration = Duration::from_millis(67);

/// A preview call to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewCall {
    /// BeginPreview; the reply must be passed back with `token`.
    Begin {
        /// Wallpaper.
        wallpaper: WallpaperId,
        /// Correlates the reply with this request.
        token: u64,
    },
    /// GetPreviewFrame.
    Frame {
        /// Preview handle.
        preview: PreviewId,
        /// Last sequence shown.
        after_sequence: u64,
    },
    /// EndPreview.
    End(PreviewId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Idle,
    Starting {
        wallpaper: WallpaperId,
        token: u64,
    },
    Active {
        wallpaper: WallpaperId,
        preview: PreviewId,
        after: u64,
        in_flight: bool,
    },
}

/// Preview state.
#[derive(Clone, Debug)]
pub struct Preview {
    state: State,
    token: u64,
    frame: Option<Frame>,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            state: State::Idle,
            token: 0,
            frame: None,
        }
    }
}

/// Whether an entry is worth an animated preview: available, with indexed or APNG content.
/// A plain image is shown by its poster.
#[must_use]
pub fn animatable(entry: &Wallpaper) -> bool {
    entry.availability == Availability::Available && has_animation(entry)
}

/// Whether an entry has animated content (indexed colour cycling or APNG). An entry without
/// either is a still; this matches the service's rule for animated wallpapers.
#[must_use]
pub fn has_animation(entry: &Wallpaper) -> bool {
    entry
        .asset_types
        .iter()
        .any(|t| matches!(t, AssetType::Indexed | AssetType::Apng))
}

impl Preview {
    /// The latest frame of the running preview; `None` means show the poster.
    #[must_use]
    pub fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }

    /// Whether frames are being polled (the GUI runs its 15 FPS timer only then).
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self.state, State::Active { .. })
    }

    /// Opens a preview for `wallpaper`, closing any previous one. With `allowed` false (no
    /// `animated_preview` capability, entry not animatable, window hidden or service
    /// unavailable) only the previous preview is closed.
    pub fn open(&mut self, wallpaper: Option<WallpaperId>, allowed: bool) -> Vec<PreviewCall> {
        let mut calls = self.close();
        if let (Some(wallpaper), true) = (wallpaper, allowed) {
            self.token = self.token.wrapping_add(1);
            self.state = State::Starting {
                wallpaper: wallpaper.clone(),
                token: self.token,
            };
            calls.push(PreviewCall::Begin {
                wallpaper,
                token: self.token,
            });
        }
        calls
    }

    /// Closes the preview: selection change, window close or reliable hide.
    pub fn close(&mut self) -> Vec<PreviewCall> {
        self.frame = None;
        // A Begin still in flight is invalidated; its reply is ended on arrival.
        self.token = self.token.wrapping_add(1);
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Active { preview, .. } => vec![PreviewCall::End(preview)],
            State::Idle | State::Starting { .. } => Vec::new(),
        }
    }

    /// BeginPreview replied. A reply for a superseded request is ended immediately.
    pub fn on_begun(&mut self, token: u64, result: Option<PreviewId>) -> Vec<PreviewCall> {
        match (&self.state, result) {
            (
                State::Starting {
                    wallpaper,
                    token: expected,
                },
                Some(preview),
            ) if *expected == token => {
                self.state = State::Active {
                    wallpaper: wallpaper.clone(),
                    preview,
                    after: 0,
                    in_flight: false,
                };
                Vec::new()
            }
            (
                State::Starting {
                    token: expected, ..
                },
                None,
            ) if *expected == token => {
                // Busy, Unavailable or NotFound: stay on the poster.
                self.state = State::Idle;
                Vec::new()
            }
            (_, Some(stale)) => vec![PreviewCall::End(stale)],
            (_, None) => Vec::new(),
        }
    }

    /// Frame timer tick. Returns a frame request when one may be sent.
    pub fn tick(&mut self, visible: bool) -> Option<PreviewCall> {
        if !visible {
            return None;
        }
        match &mut self.state {
            State::Active {
                preview,
                after,
                in_flight,
                ..
            } if !*in_flight => {
                *in_flight = true;
                Some(PreviewCall::Frame {
                    preview: preview.clone(),
                    after_sequence: *after,
                })
            }
            _ => None,
        }
    }

    /// GetPreviewFrame replied. `Ok(None)` means unchanged or not ready. `Err(())` means the
    /// handle is gone (expired, NotFound); the preview falls back to the poster.
    pub fn on_frame(&mut self, preview: &PreviewId, result: Result<Option<Frame>, ()>) {
        let State::Active {
            preview: current,
            after,
            in_flight,
            ..
        } = &mut self.state
        else {
            return;
        };
        if current != preview {
            return;
        }
        *in_flight = false;
        match result {
            Ok(Some(frame)) if frame.sequence > *after => {
                *after = frame.sequence;
                self.frame = Some(frame);
            }
            Ok(_) => {}
            Err(()) => {
                self.state = State::Idle;
                self.frame = None;
            }
        }
    }

    /// The wallpaper being previewed or starting.
    #[must_use]
    pub fn wallpaper(&self) -> Option<&WallpaperId> {
        match &self.state {
            State::Idle => None,
            State::Starting { wallpaper, .. } | State::Active { wallpaper, .. } => Some(wallpaper),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{FOREST, HARBOUR, wallpaper, wid};

    const P1: &str = "51000000-0000-4000-8000-000000000001";
    const P2: &str = "52000000-0000-4000-8000-000000000002";

    fn pid(s: &str) -> PreviewId {
        PreviewId::parse(s).unwrap()
    }

    fn frame(sequence: u64) -> Frame {
        Frame {
            width: 1,
            height: 1,
            sequence,
            rgba_bytes: vec![0, 0, 0, 255],
        }
    }

    fn started() -> Preview {
        let mut p = Preview::default();
        let calls = p.open(Some(wid(HARBOUR)), true);
        let PreviewCall::Begin { token, .. } = calls[0].clone() else {
            panic!()
        };
        assert!(p.on_begun(token, Some(pid(P1))).is_empty());
        p
    }

    #[test]
    fn one_request_in_flight_and_sequence_advances() {
        let mut p = started();
        let call = p.tick(true).unwrap();
        assert_eq!(
            call,
            PreviewCall::Frame {
                preview: pid(P1),
                after_sequence: 0
            }
        );
        assert_eq!(
            p.tick(true),
            None,
            "second tick while a request is in flight"
        );
        p.on_frame(&pid(P1), Ok(Some(frame(1))));
        assert_eq!(p.frame().unwrap().sequence, 1);
        assert_eq!(
            p.tick(true),
            Some(PreviewCall::Frame {
                preview: pid(P1),
                after_sequence: 1
            })
        );
        // An old or repeated sequence is not shown.
        p.on_frame(&pid(P1), Ok(Some(frame(1))));
        assert_eq!(p.frame().unwrap().sequence, 1);
    }

    #[test]
    fn hidden_window_sends_no_frame_requests() {
        let mut p = started();
        assert_eq!(p.tick(false), None);
        let calls = p.close();
        assert_eq!(calls, vec![PreviewCall::End(pid(P1))]);
        assert_eq!(p.tick(true), None);
        assert!(p.frame().is_none());
    }

    #[test]
    fn selection_change_ends_old_and_begins_new() {
        let mut p = started();
        let calls = p.open(Some(wid(FOREST)), true);
        assert_eq!(calls[0], PreviewCall::End(pid(P1)));
        assert!(
            matches!(&calls[1], PreviewCall::Begin { wallpaper, .. } if *wallpaper == wid(FOREST))
        );
        // A late frame for the old preview is discarded.
        p.on_frame(&pid(P1), Ok(Some(frame(5))));
        assert!(p.frame().is_none());
    }

    #[test]
    fn stale_begin_reply_is_ended() {
        let mut p = Preview::default();
        let first = p.open(Some(wid(HARBOUR)), true);
        let PreviewCall::Begin { token: old, .. } = first[0].clone() else {
            panic!()
        };
        p.open(Some(wid(FOREST)), true);
        assert_eq!(
            p.on_begun(old, Some(pid(P2))),
            vec![PreviewCall::End(pid(P2))]
        );
        assert!(!p.is_active());
    }

    #[test]
    fn capability_off_shows_poster_without_begin() {
        let mut p = Preview::default();
        assert!(p.open(Some(wid(HARBOUR)), false).is_empty());
        assert!(!p.is_active() && p.frame().is_none());
    }

    #[test]
    fn expired_handle_falls_back_to_poster() {
        let mut p = started();
        p.tick(true);
        p.on_frame(&pid(P1), Ok(Some(frame(1))));
        p.tick(true);
        p.on_frame(&pid(P1), Err(()));
        assert!(!p.is_active() && p.frame().is_none());
    }

    #[test]
    fn only_available_animated_entries_are_previewed() {
        let mut w = wallpaper(HARBOUR, "Harbour");
        assert!(animatable(&w));
        w.asset_types = vec![AssetType::Image];
        assert!(!animatable(&w));
        w.asset_types = vec![AssetType::Apng];
        w.availability = Availability::Missing;
        assert!(!animatable(&w));
    }
}
