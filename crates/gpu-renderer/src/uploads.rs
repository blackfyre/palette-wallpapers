//! Upload discipline (handover §4.3; G6).
//!
//! Static image and index textures are uploaded once, when a scene is
//! prepared on a device. After that, a tick uploads only what changed: an
//! indexed layer's evaluated palette (at most 256 entries) when it differs
//! from the uploaded one, and an APNG layer's composed frame when the
//! presented frame changes. [`UploadPlan`] makes these decisions without a GPU,
//! so the rules are testable anywhere; [`crate::GpuScene`] carries them out.

use scene_core::colour::Premul;
use scene_core::{LayerSource, SceneRenderer};

/// Upload counters since a scene was prepared on its device.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UploadCounters {
    /// Static image textures uploaded.
    pub image_textures: u64,
    /// R8Uint index textures uploaded.
    pub index_textures: u64,
    /// Palette texture uploads.
    pub palette_uploads: u64,
    /// Streamed APNG frame uploads.
    pub apng_frame_uploads: u64,
    /// Bytes written to the device by all of the above.
    pub bytes: u64,
}

impl UploadCounters {
    /// Uploads of image data: static images, index textures and APNG frames.
    /// A palette-only tick leaves this unchanged.
    pub fn image_data_uploads(&self) -> u64 {
        self.image_textures + self.index_textures + self.apng_frame_uploads
    }
}

/// One upload that a tick needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upload {
    /// Upload layer `layer`'s evaluated palette.
    Palette {
        /// Layer index.
        layer: usize,
    },
    /// Upload layer `layer`'s composed APNG canvas.
    ApngFrame {
        /// Layer index.
        layer: usize,
    },
}

#[derive(Debug, Clone)]
enum LayerState {
    Static,
    Indexed { uploaded: Option<Vec<Premul>> },
    Apng { uploaded: Option<usize> },
}

/// Tracks what each layer's device textures hold.
#[derive(Debug, Clone)]
pub struct UploadPlan {
    layers: Vec<LayerState>,
}

impl UploadPlan {
    /// A plan for a freshly prepared scene: static textures are uploaded,
    /// palettes and APNG frames not yet.
    pub fn new(renderer: &SceneRenderer) -> UploadPlan {
        UploadPlan {
            layers: renderer
                .layers()
                .map(|layer| match layer.source {
                    LayerSource::Image(_) => LayerState::Static,
                    LayerSource::Indexed { .. } => LayerState::Indexed { uploaded: None },
                    LayerSource::Apng { .. } => LayerState::Apng { uploaded: None },
                })
                .collect(),
        }
    }

    /// The uploads needed after `renderer` was advanced, recorded as done.
    pub fn plan(&mut self, renderer: &SceneRenderer) -> Vec<Upload> {
        let mut uploads = Vec::new();
        for (layer, (state, view)) in self.layers.iter_mut().zip(renderer.layers()).enumerate() {
            match (state, view.source) {
                (LayerState::Indexed { uploaded }, LayerSource::Indexed { evaluated, .. })
                    if uploaded.as_deref() != Some(evaluated) =>
                {
                    *uploaded = Some(evaluated.to_vec());
                    uploads.push(Upload::Palette { layer });
                }
                (LayerState::Apng { uploaded }, LayerSource::Apng { frame, .. })
                    if *uploaded != Some(frame) =>
                {
                    *uploaded = Some(frame);
                    uploads.push(Upload::ApngFrame { layer });
                }
                _ => {}
            }
        }
        uploads
    }
}
