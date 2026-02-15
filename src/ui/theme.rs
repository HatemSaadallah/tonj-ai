pub mod colors;
pub mod layout;
pub mod animations;

pub fn global_css() -> String {
    let mut css = String::new();
    css.push_str(colors::COLORS);
    css.push_str(layout::LAYOUT);
    css.push_str(animations::ANIMATIONS);
    css
}
