use std::time::Duration;

use gpui::{App, Entity};

use crate::Store;

mod capsule;
mod panel;
mod row;
#[cfg(feature = "headless")]
pub mod sample;

pub use capsule::Capsule;
pub use panel::Panel;

const TICK: Duration = Duration::from_millis(160);

/// 页面关掉也照样提交
pub(super) fn mark_later(
    store: &Entity<Store>,
    id: &str,
    done: bool,
    then: impl FnOnce(&mut App) + 'static,
    cx: &App,
) {
    let (store, id) = (store.clone(), id.to_string());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(TICK).await;
        cx.update(|cx| {
            then(cx);
            store.update(cx, |s, cx| {
                s.act(cx, |model, _, out| model.tasks.mark(&id, done, out));
            });
        });
    })
    .detach();
}
