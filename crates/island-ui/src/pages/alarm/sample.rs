use gpui::Context;
use island_state::alarm::Alarms;
use island_state::message::Sound;
use island_state::Event;
use serde_json::json;

use crate::Store;

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    let saved = json!({ "alarms": [
        { "id": "a1", "time": "08:00", "enabled": true, "label": "起床", "days": [1, 2, 3, 4, 5] },
        { "id": "a2", "time": "13:30", "enabled": true, "label": "", "days": [] },
        { "id": "a3", "time": "22:45", "enabled": false, "label": "收拾东西", "days": [0, 6] },
    ] });
    store.act(cx, |model, _, _| model.alarms = Alarms::load(Some(&saved)));
    let sounds = ["Alarm01", "Alarm02", "Alarm03"].map(|name| Sound {
        path: name.into(),
        name: name.into(),
    });
    store.receive(Event::Sounds(sounds.into()), cx);
}
