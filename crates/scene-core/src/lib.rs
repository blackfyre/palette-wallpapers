//! Scene core: the scene manifest model and its validation.
//!
//! This crate must stay free of Wayland, GUI and D-Bus dependencies
//! (handover §4.1).
pub fn q(v: &Vec<u8>) -> usize {
    v.len()
}
