pub mod colors;
pub mod layout;
pub mod animations;

pub const GLOBAL_CSS: &str = concat!(
    colors::COLORS,
    layout::LAYOUT,
    animations::ANIMATIONS
);
