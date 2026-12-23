use gpui::prelude::*;
use gpui::{AnyView, App, Entity, Window};
use island_state::model::Owner;
use island_state::Page;

use crate::{pages, Store};

pub fn panel(page: Page, store: &Entity<Store>, window: &mut Window, cx: &mut App) -> AnyView {
    macro_rules! make {
        ($app:ident) => {
            cx.new(|cx| pages::$app::Panel::new(store.clone(), window, cx))
                .into()
        };
    }
    match page {
        Page::Weather => make!(weather),
        Page::Music => make!(music),
        Page::Agents => make!(agents),
        Page::Tasks => make!(tasks),
        Page::Calendar => make!(calendar),
        Page::Alarm => make!(alarm),
        Page::Clipboard => make!(clipboard),
        Page::Messages => make!(messages),
    }
}

pub fn capsule(owner: Owner, store: &Entity<Store>, window: &mut Window, cx: &mut App) -> AnyView {
    macro_rules! make {
        ($app:ident) => {
            cx.new(|cx| pages::$app::Capsule::new(store.clone(), window, cx))
                .into()
        };
    }
    match owner {
        Owner::Tasks => make!(tasks),
        Owner::Messages => make!(messages),
        Owner::Agents => make!(agents),
        Owner::Music => make!(music),
        Owner::Alarm => make!(alarm),
    }
}
