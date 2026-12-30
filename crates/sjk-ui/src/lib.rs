//! Renderer-independent retained UI primitives.
//!
//! The crate owns logical layout, widget identity, themes, input routing,
//! deterministic animation and renderer-neutral draw commands. Platform and
//! GPU integration deliberately remain with the consuming application.

pub mod acrylic;
mod animation;
mod arc;
mod aura;
mod document;
mod draw;
mod effects;
mod geometry;
mod input;
mod layout;
mod picture_shine;
mod shine;

mod theme;
mod tree;

pub use animation::{Easing, Tween};
pub use arc::{
    ArcSegment, MAX_ARC_SEGMENTS, arc_bounds, arc_distance, knockout_coverage, knockout_remainder,
    segments as arc_segments, span as arc_span,
};
pub use aura::{StrafeAura, shade as strafe_aura_shade, strafe_gain, strafe_peak};
pub use document::{
    ArcStyle, HudLayoutDocument, HudWidget, HudWidgetKind, StyleOverrides, VisibilityCondition,
};
pub use draw::{
    DrawCommand, DrawList, FontWeight, Gradient, POLYGON_POINTS, TextAlign, TextId, TextOverflow,
    TextureId,
};
pub use effects::{
    BORDER_INSIDE, BORDER_LAP, BORDER_OUTSIDE, Effect, EffectKind, GLOW_REACH, METEORS,
    SHIMMER_SWEEP, SPARKLE_CELL, perimeter_position, pieces as effect_pieces,
    shade as effect_shade,
};
pub use geometry::{Color, Insets, Rect, Vec2};
pub use input::{AbstractAction, InputEvent, InputRouter, PointerButton, UiEvent, UiEventKind};
pub use layout::{
    Align, Anchor, Axis, Dimension, FlexLayout, LayoutContext, LayoutEngine, LayoutKind,
    LayoutScratch, SizeSpec,
};
pub use picture_shine::{
    BLOOM_LOD, GLINT_CELLS, GLINT_PERIOD, GLINT_TIME, MARGIN as PICTURE_SHINE_MARGIN,
    PULSE_SECONDS, PictureShine, RIM_LOD, RIM_SPREAD, diagonal as picture_shine_diagonal,
    shade as picture_shine_shade,
};
pub use shine::{
    CardShine, SUN_CORE, SUN_INNER, SUN_RIM_COOL, SUN_RIM_HOT, ShineKind, shade as card_shine_shade,
};
pub use theme::{MotionTokens, RadiusTokens, SpacingTokens, Theme, TypeTokens};
pub use tree::{Widget, WidgetId, WidgetTree};

/// Read-only values consumed by data-bound widgets.
///
/// The framework assigns no meaning to binding names. A game/client adapter
/// exposes an intentionally narrow projection rather than raw simulation
/// structures.
pub trait HudDataSource {
    /// Resolve a numeric binding.
    fn number(&self, binding: &str) -> Option<f32>;

    /// Resolve a textual binding.
    fn text(&self, binding: &str) -> Option<&str>;

    /// Resolve a boolean binding or visibility predicate.
    fn flag(&self, binding: &str) -> Option<bool>;
}
