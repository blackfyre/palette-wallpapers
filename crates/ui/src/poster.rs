//! Poster image handles.
//!
//! Posters are static t=0 frames from GetPoster (handover §4.4), fetched per box size and
//! cached per epoch. Callers drop the cache when the service epoch changes, when the applet
//! popup closes (FR-01: closing releases preview UI resources) and when a wallpaper is removed.

use std::collections::HashMap;

use cosmic::widget::image::Handle;
use ipc_contract::ids::WallpaperId;
use ipc_contract::wire::Frame;

/// A poster request size in physical pixels, within the contract's 640 × 360 box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxSize {
    /// Width, 1–640.
    pub width: u32,
    /// Height, 1–360.
    pub height: u32,
}

/// Large poster: the applet's current wallpaper and the library's detail pane.
pub const LARGE: BoxSize = BoxSize {
    width: 640,
    height: 360,
};

/// Small poster: recents and gallery thumbnails.
pub const SMALL: BoxSize = BoxSize {
    width: 256,
    height: 144,
};

/// Converts a validated frame into an image handle.
#[must_use]
pub fn handle(frame: Frame) -> Handle {
    Handle::from_rgba(frame.width, frame.height, frame.rgba_bytes)
}

/// Poster state of one entry and size.
#[derive(Clone, Debug)]
pub enum Slot {
    /// Requested, not yet arrived.
    Loading,
    /// Ready.
    Ready(Handle),
    /// The service could not produce it; show a placeholder.
    Failed,
}

/// Poster cache.
#[derive(Clone, Debug, Default)]
pub struct Posters {
    slots: HashMap<(WallpaperId, BoxSize), Slot>,
}

impl Posters {
    /// The slot for `id` at `size`.
    #[must_use]
    pub fn get(&self, id: &WallpaperId, size: BoxSize) -> Option<&Slot> {
        self.slots.get(&(id.clone(), size))
    }

    /// Marks a poster as requested. Returns `false` if it is already known, so the caller
    /// sends no duplicate request.
    pub fn request(&mut self, id: &WallpaperId, size: BoxSize) -> bool {
        if self.slots.contains_key(&(id.clone(), size)) {
            return false;
        }
        self.slots.insert((id.clone(), size), Slot::Loading);
        true
    }

    /// Stores a reply.
    pub fn store(&mut self, id: WallpaperId, size: BoxSize, frame: Option<Frame>) {
        let slot = frame.map_or(Slot::Failed, |f| Slot::Ready(handle(f)));
        self.slots.insert((id, size), slot);
    }

    /// Drops everything.
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// Drops the posters of one entry.
    pub fn forget(&mut self, id: &WallpaperId) {
        self.slots.retain(|(k, _), _| k != id);
    }
}
