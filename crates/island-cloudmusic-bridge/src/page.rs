//! 除 deliver 外只在渲染线程调用

use std::cell::Cell;
use std::os::raw::c_int;
use std::ptr::null_mut;

use crate::cef::{
    exports, BorrowedCefString, CefFrame, CefRef, CefStringUtf16, CefTask, CefV8Context,
    CefV8Handler, CefV8Value, Object, TID_RENDERER, V8_DONTENUM,
};
use crate::link;

const BOOTSTRAP_JS: &str = include_str!("../js/bridge.js");
const SCRIPT_URL: &str = "topisland://bridge/bootstrap.js";
/// 与 bridge.js 一致
const SEND: &str = "__topIslandSend";
/// 与 bridge.js 一致
const RECEIVE: &str = "__topIslandReceive";

thread_local! {
    /// 不可随线程释放 退出时 CEF 已先关闭
    static OWNER: Cell<*mut CefFrame> = const { Cell::new(null_mut()) };
}

pub fn install(frame: &CefRef<CefFrame>, context: &CefRef<CefV8Context>) -> Option<()> {
    if unsafe { (frame.is_main?)(frame.as_ptr()) } == 0 || !url(frame)?.starts_with("orpheus://") {
        return None;
    }
    let name = BorrowedCefString::new(SEND);
    let name = name.as_cef();
    let handler = Object::create(
        |base| CefV8Handler {
            base,
            execute: Some(on_send),
        },
        frame.clone(),
    );
    unsafe {
        let send = (exports()?.create_function)(&name, handler.into_raw());
        let send = CefRef::take(send)?;
        let global = CefRef::take((context.get_global?)(context.as_ptr()))?;
        let set = global.set_value_bykey?;
        set(global.as_ptr(), &name, send.into_raw(), V8_DONTENUM);
    }
    execute(frame, BOOTSTRAP_JS)
}

/// 任意线程可调
pub fn deliver(text: &str) {
    let Some(exports) = exports() else { return };
    let text = serde_json::Value::from(text);
    let task = Object::create(
        |base| CefTask {
            base,
            execute: Some(on_deliver),
        },
        format!("window.{RECEIVE}&&window.{RECEIVE}({text})"),
    );
    unsafe { (exports.post_task)(TID_RENDERER, task.into_raw()) };
}

unsafe extern "system" fn on_send(
    handler: *mut CefV8Handler,
    _name: *const CefStringUtf16,
    object: *mut CefV8Value,
    count: usize,
    args: *const *mut CefV8Value,
    _retval: *mut *mut CefV8Value,
    _exception: *mut CefStringUtf16,
) -> c_int {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        // 参数的引用已转交过来 不用也要释放
        let _object = CefRef::take(object);
        let args: Vec<_> = (0..count).map(|i| CefRef::take(*args.add(i))).collect();
        let frame = Object::<CefV8Handler, CefRef<CefFrame>>::data(handler);
        let text = args.first().and_then(Option::as_ref).and_then(text_of);
        if let Some(text) = text.filter(|_| owns(frame)) {
            link::send(text);
        }
    }));
    1
}

unsafe extern "system" fn on_deliver(task: *mut CefTask) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let code = Object::<CefTask, String>::data(task);
        if let Some(frame) = CefRef::share(OWNER.get()).filter(is_valid) {
            execute(&frame, code);
        }
    }));
}

/// 多个窗口只认最先上报的
fn owns(frame: &CefRef<CefFrame>) -> bool {
    let owner = unsafe { CefRef::share(OWNER.get()) };
    if let Some(owner) = owner.filter(is_valid) {
        return id(&owner) == id(frame);
    }
    let old = OWNER.replace(frame.clone().into_raw());
    drop(unsafe { CefRef::take(old) });
    true
}

fn is_valid(frame: &CefRef<CefFrame>) -> bool {
    frame
        .is_valid
        .is_some_and(|f| unsafe { f(frame.as_ptr()) } != 0)
}

fn id(frame: &CefRef<CefFrame>) -> Option<i64> {
    frame.get_identifier.map(|f| unsafe { f(frame.as_ptr()) })
}

fn url(frame: &CefRef<CefFrame>) -> Option<String> {
    unsafe { own_string((frame.get_url?)(frame.as_ptr())) }
}

fn text_of(value: &CefRef<CefV8Value>) -> Option<String> {
    unsafe {
        if (value.is_string?)(value.as_ptr()) == 0 {
            return None;
        }
        own_string((value.get_string_value?)(value.as_ptr()))
    }
}

unsafe fn own_string(s: *mut CefStringUtf16) -> Option<String> {
    unsafe {
        let text = s.as_ref().map(CefStringUtf16::read);
        if !s.is_null() {
            (exports()?.free_string)(s);
        }
        text
    }
}

fn execute(frame: &CefRef<CefFrame>, code: &str) -> Option<()> {
    let code = BorrowedCefString::new(code);
    let url = BorrowedCefString::new(SCRIPT_URL);
    unsafe { (frame.execute_java_script?)(frame.as_ptr(), &code.as_cef(), &url.as_cef(), 0) };
    Some(())
}
