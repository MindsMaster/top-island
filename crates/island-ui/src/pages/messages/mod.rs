mod avatar;
mod capsule;
mod panel;
#[cfg(feature = "headless")]
pub mod sample;

pub use capsule::Capsule;
pub use panel::Panel;

/// 换行和连续空白并成一个空格
fn line(text: &str) -> gpui::SharedString {
    text.split_whitespace().collect::<Vec<_>>().join(" ").into()
}
