use std::sync::OnceLock;

pub use island_state::Event;

type Sink = Box<dyn Fn(Event) + Send + Sync>;

static SINK: OnceLock<Sink> = OnceLock::new();

/// 须先于各服务启动 只认第一次
pub fn listen(sink: impl Fn(Event) + Send + Sync + 'static) {
    let _ = SINK.set(Box::new(sink));
}

pub(crate) fn emit(event: Event) {
    if let Some(sink) = SINK.get() {
        sink(event);
    }
}
