use std::time::Duration;

use gpui::prelude::*;
use gpui::{div, Context, Entity, Task, Window};
use island_core::AppSettings;
use island_state::message::IntegrationStatus as Status;
use island_state::settings::Grant;
use island_state::{Command, Lang};

use super::{heading, line, small, switch, Title};
use crate::look::Look;
use crate::strings as s;
use crate::widgets::{Button, Fold};
use crate::Store;

const POLL: Duration = Duration::from_secs(2);

struct Player {
    /// 与后端 Integration 的 id 一致
    id: &'static str,
    name: Title,
    hint: Title,
    on: fn(&mut AppSettings) -> &mut bool,
}

const PLAYERS: [Player; 3] = [
    Player {
        id: "netease",
        name: s::music_netease_label,
        hint: s::settings_music_hint,
        on: |s| &mut s.music.netease_bridge,
    },
    Player {
        id: "kugou",
        name: s::music_kugou_label,
        hint: s::settings_music_kugou_hint,
        on: |s| &mut s.music.kugou_bridge,
    },
    Player {
        id: "qqmusic",
        name: s::music_qq_label,
        hint: s::settings_music_qq_hint,
        on: |s| &mut s.music.qqmusic_bridge,
    },
];

pub(super) struct Music {
    store: Entity<Store>,
    _poll: Task<()>,
}

impl Music {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            while this.update(cx, Self::ask).is_ok() {
                cx.background_executor().timer(POLL).await;
            }
        });
        Self { store, _poll: poll }
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            let music = &store.model.settings.music;
            if music.netease_bridge || music.kugou_bridge || music.qqmusic_bridge {
                store.act(cx, |_, _, out| out.push(Command::Integrations));
            }
        });
    }

    fn player(&self, player: &Player, cx: &mut Context<Self>) -> impl IntoElement {
        let id = player.id;
        let c = Look::get(cx).palette();
        let model = &self.store.read(cx).model;
        let lang = model.lang();
        let on = *(player.on)(&mut model.settings.clone());
        let status = model.integrations.iter().find(|i| i.id == id);
        let status = status.map_or(Status::NotDetected, |i| i.status);
        let grant = model.setup.grant(id);
        let stuck = status == Status::NoPermission;
        let open = on && (stuck || matches!(grant, Some(Grant::Asking | Grant::Granted)));
        let text = match grant {
            Some(Grant::Cancelled) => s::bridge_grant_cancelled(lang),
            Some(Grant::Failed) => s::bridge_grant_fail(lang),
            Some(Grant::Asking) => s::bridge_granting(lang),
            None if stuck => s::bridge_grant_hint(lang),
            // 收起途中不换字
            Some(Grant::Granted) | None => s::bridge_grant_ok(lang),
        };
        let busy = matches!(grant, Some(Grant::Asking | Grant::Granted)) || !stuck;
        let store = self.store.clone();
        let (word, bad) = tell(status, lang);
        div()
            .child(
                switch(id, (player.name)(lang), &self.store, cx, player.on)
                    .hint((player.hint)(lang))
                    .when(on, |el| {
                        el.child(small(cx).when(bad, |el| el.text_color(c.warn)).child(word))
                    }),
            )
            .child(
                Fold::new(format!("grant-{id}"), open).child(
                    line()
                        .child(small(cx).flex_1().min_w_0().child(text))
                        .child(
                            Button::new(format!("ask-{id}"), s::bridge_grant(lang))
                                .small()
                                .disabled(busy)
                                .on_click(move |_, _, cx| {
                                    store.update(cx, |store, cx| {
                                        store.act(cx, |model, _, out| {
                                            model.setup.ask_grant(id, out)
                                        });
                                    });
                                }),
                        ),
                ),
            )
    }
}

/// 后一项为需要处理
fn tell(status: Status, lang: Lang) -> (&'static str, bool) {
    match status {
        Status::NotDetected => (s::bridge_status_not_detected(lang), false),
        Status::Installed => (s::bridge_status_installed(lang), false),
        Status::Connecting => (s::bridge_status_connecting(lang), false),
        Status::Connected => (s::bridge_status_connected(lang), false),
        Status::NeedsRestart => (s::bridge_status_needs_restart(lang), true),
        Status::NoPermission => (s::bridge_status_no_permission(lang), true),
        Status::Conflict => (s::bridge_status_conflict(lang), true),
        Status::Unsupported => (s::bridge_status_unsupported(lang), true),
        Status::Failed => (s::bridge_status_failed(lang), true),
    }
}

impl Render for Music {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.store.read(cx).lang();
        let show = switch(
            "music-poll",
            s::diag_music_poll(lang),
            &self.store,
            cx,
            |s| &mut s.diagnostics.music_poll,
        );
        div()
            .child(show)
            .child(heading(s::settings_music_title(lang), cx))
            .children(PLAYERS.each_ref().map(|player| self.player(player, cx)))
    }
}
