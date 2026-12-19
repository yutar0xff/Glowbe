//! Spherical Layer Compositor, Cue Scheduler, and Layer lifecycle.

pub mod compositor;
pub mod cue;
pub mod layer;

pub use compositor::Compositor;
pub use cue::{CueAction, CueScheduler, CueSpec, CueStep};
pub use layer::{
    BlendMode, DisconnectPolicy, EnvelopeSpec, Layer, LayerPatch, LayerSummary, LayerUpsert,
    LeaseSpec, SignalBinding, SphereTransform,
};
