//! CEF 91 C API 绑定 布局须逐字节一致
//! usize 占位保偏移

use std::ffi::c_void;
use std::ops::Deref;
use std::os::raw::c_int;
use std::ptr::NonNull;
use std::sync::atomic::{fence, AtomicUsize, Ordering};
use std::sync::OnceLock;

pub const TID_RENDERER: c_int = 6;
pub const V8_DONTENUM: c_int = 1 << 1;

pub type CreateFunctionFn =
    unsafe extern "C" fn(*const CefStringUtf16, *mut CefV8Handler) -> *mut CefV8Value;
pub type PostTaskFn = unsafe extern "C" fn(c_int, *mut CefTask) -> c_int;
pub type FreeStringFn = unsafe extern "C" fn(*mut CefStringUtf16);

pub struct Exports {
    pub create_function: CreateFunctionFn,
    pub post_task: PostTaskFn,
    pub free_string: FreeStringFn,
}

pub static EXPORTS: OnceLock<Exports> = OnceLock::new();

pub fn exports() -> Option<&'static Exports> {
    EXPORTS.get()
}

/// cef_string_t 为 UTF-16 dtor None 不拥有缓冲区
#[repr(C)]
pub struct CefStringUtf16 {
    pub str_: *mut u16,
    pub length: usize,
    pub dtor: Option<unsafe extern "system" fn(*mut u16)>,
}

impl CefStringUtf16 {
    pub fn read(&self) -> String {
        if self.str_.is_null() {
            return String::new();
        }
        let units = unsafe { std::slice::from_raw_parts(self.str_, self.length) };
        String::from_utf16_lossy(units)
    }
}

#[repr(C)]
pub struct CefBaseRefCounted {
    pub size: usize,
    pub add_ref: Option<unsafe extern "system" fn(*mut CefBaseRefCounted)>,
    pub release: Option<unsafe extern "system" fn(*mut CefBaseRefCounted) -> c_int>,
    pub has_one_ref: Option<unsafe extern "system" fn(*mut CefBaseRefCounted) -> c_int>,
    pub has_at_least_one_ref: Option<unsafe extern "system" fn(*mut CefBaseRefCounted) -> c_int>,
}

pub type GetRenderProcessHandlerFn =
    unsafe extern "system" fn(*mut CefApp) -> *mut CefRenderProcessHandler;

#[repr(C)]
pub struct CefApp {
    pub base: CefBaseRefCounted,
    pub on_before_command_line_processing: usize,
    pub on_register_custom_schemes: usize,
    pub get_resource_bundle_handler: usize,
    pub get_browser_process_handler: usize,
    pub get_render_process_handler: Option<GetRenderProcessHandlerFn>,
}

pub type OnContextCreatedFn = unsafe extern "system" fn(
    *mut CefRenderProcessHandler,
    *mut c_void, // cef_browser_t*
    *mut CefFrame,
    *mut CefV8Context,
);

#[repr(C)]
pub struct CefRenderProcessHandler {
    pub base: CefBaseRefCounted,
    pub on_web_kit_initialized: usize,
    pub on_browser_created: usize,
    pub on_browser_destroyed: usize,
    pub get_load_handler: usize,
    pub on_context_created: Option<OnContextCreatedFn>,
    pub on_context_released: usize,
    pub on_uncaught_exception: usize,
    pub on_focused_node_changed: usize,
    pub on_process_message_received: usize,
}

pub type ExecuteJavaScriptFn = unsafe extern "system" fn(
    *mut CefFrame,
    *const CefStringUtf16, // code
    *const CefStringUtf16, // script_url
    c_int,                 // start_line
);
pub type IsMainFn = unsafe extern "system" fn(*mut CefFrame) -> c_int;
pub type GetUrlFn = unsafe extern "system" fn(*mut CefFrame) -> *mut CefStringUtf16;

#[repr(C)]
pub struct CefFrame {
    pub base: CefBaseRefCounted,
    pub is_valid: Option<unsafe extern "system" fn(*mut CefFrame) -> c_int>,
    pub undo: usize,
    pub redo: usize,
    pub cut: usize,
    pub copy: usize,
    pub paste: usize,
    pub del: usize,
    pub select_all: usize,
    pub view_source: usize,
    pub get_source: usize,
    pub get_text: usize,
    pub load_request: usize,
    pub load_url: usize,
    pub execute_java_script: Option<ExecuteJavaScriptFn>,
    pub is_main: Option<IsMainFn>,
    pub is_focused: usize,
    pub get_name: usize,
    pub get_identifier: Option<unsafe extern "system" fn(*mut CefFrame) -> i64>,
    pub get_parent: usize,
    pub get_url: Option<GetUrlFn>,
    pub get_browser: usize,
    pub get_v8context: usize,
    pub visit_dom: usize,
    pub create_urlrequest: usize,
    pub send_process_message: usize,
}

/// 只声明到用得上的字段 不可自建
#[repr(C)]
pub struct CefV8Context {
    pub base: CefBaseRefCounted,
    pub get_task_runner: usize,
    pub is_valid: usize,
    pub get_browser: usize,
    pub get_frame: usize,
    pub get_global: Option<unsafe extern "system" fn(*mut CefV8Context) -> *mut CefV8Value>,
}

pub type SetValueByKeyFn = unsafe extern "system" fn(
    *mut CefV8Value,
    *const CefStringUtf16, // key
    *mut CefV8Value,
    c_int, // cef_v8_propertyattribute_t
) -> c_int;

/// 只声明到用得上的字段 不可自建
#[repr(C)]
pub struct CefV8Value {
    pub base: CefBaseRefCounted,
    pub is_valid: usize,
    pub is_undefined: usize,
    pub is_null: usize,
    pub is_bool: usize,
    pub is_int: usize,
    pub is_uint: usize,
    pub is_double: usize,
    pub is_date: usize,
    pub is_string: Option<unsafe extern "system" fn(*mut CefV8Value) -> c_int>,
    pub is_object: usize,
    pub is_array: usize,
    pub is_array_buffer: usize,
    pub is_function: usize,
    pub is_same: usize,
    pub get_bool_value: usize,
    pub get_int_value: usize,
    pub get_uint_value: usize,
    pub get_double_value: usize,
    pub get_date_value: usize,
    pub get_string_value: Option<unsafe extern "system" fn(*mut CefV8Value) -> *mut CefStringUtf16>,
    pub is_user_created: usize,
    pub has_exception: usize,
    pub get_exception: usize,
    pub clear_exception: usize,
    pub will_rethrow_exceptions: usize,
    pub set_rethrow_exceptions: usize,
    pub has_value_bykey: usize,
    pub has_value_byindex: usize,
    pub delete_value_bykey: usize,
    pub delete_value_byindex: usize,
    pub get_value_bykey: usize,
    pub get_value_byindex: usize,
    pub set_value_bykey: Option<SetValueByKeyFn>,
}

pub type V8ExecuteFn = unsafe extern "system" fn(
    *mut CefV8Handler,
    *const CefStringUtf16, // name
    *mut CefV8Value,       // object
    usize,
    *const *mut CefV8Value, // arguments
    *mut *mut CefV8Value,   // retval
    *mut CefStringUtf16,    // exception
) -> c_int;

#[repr(C)]
pub struct CefV8Handler {
    pub base: CefBaseRefCounted,
    pub execute: Option<V8ExecuteFn>,
}

#[repr(C)]
pub struct CefTask {
    pub base: CefBaseRefCounted,
    pub execute: Option<unsafe extern "system" fn(*mut CefTask)>,
}

/// # Safety
/// 首字段须为 CefBaseRefCounted 且为 repr(C)
pub unsafe trait Counted {}
unsafe impl Counted for CefFrame {}
unsafe impl Counted for CefV8Context {}
unsafe impl Counted for CefV8Value {}
unsafe impl Counted for CefV8Handler {}
unsafe impl Counted for CefTask {}

/// 传给 CEF 的参数须用 into_raw 转交
pub struct CefRef<T: Counted>(NonNull<T>);

impl<T: Counted> CefRef<T> {
    /// 接手 CEF 转交的引用
    pub unsafe fn take(p: *mut T) -> Option<Self> {
        NonNull::new(p).map(Self)
    }

    /// 另加一份引用
    pub unsafe fn share(p: *mut T) -> Option<Self> {
        let p = NonNull::new(p)?;
        let base = p.cast::<CefBaseRefCounted>().as_ptr();
        unsafe { ((*base).add_ref?)(base) };
        Some(Self(p))
    }

    pub fn as_ptr(&self) -> *mut T {
        self.0.as_ptr()
    }

    pub fn into_raw(self) -> *mut T {
        std::mem::ManuallyDrop::new(self).as_ptr()
    }
}

impl<T: Counted> Clone for CefRef<T> {
    fn clone(&self) -> Self {
        unsafe { Self::share(self.as_ptr()) }.expect("add_ref")
    }
}

impl<T: Counted> Deref for CefRef<T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { self.0.as_ref() }
    }
}

impl<T: Counted> Drop for CefRef<T> {
    fn drop(&mut self) {
        let base = self.0.cast::<CefBaseRefCounted>().as_ptr();
        unsafe {
            if let Some(release) = (*base).release {
                release(base);
            }
        }
    }
}

/// 交给 CEF 计数的自建对象
#[repr(C)]
pub struct Object<T: Counted, D> {
    raw: T,
    refs: AtomicUsize,
    data: D,
}

impl<T: Counted, D> Object<T, D> {
    pub fn create(raw: impl FnOnce(CefBaseRefCounted) -> T, data: D) -> CefRef<T> {
        let base = CefBaseRefCounted {
            size: size_of::<T>(),
            add_ref: Some(Self::add_ref),
            release: Some(Self::release),
            has_one_ref: Some(Self::has_one_ref),
            has_at_least_one_ref: Some(Self::has_at_least_one_ref),
        };
        let object = Box::new(Self {
            raw: raw(base),
            refs: AtomicUsize::new(1),
            data,
        });
        CefRef(NonNull::from(Box::leak(object)).cast())
    }

    /// raw 须出自同类型的 create
    pub unsafe fn data<'a>(raw: *mut T) -> &'a D {
        unsafe { &(*raw.cast::<Self>()).data }
    }

    unsafe fn refs<'a>(base: *mut CefBaseRefCounted) -> &'a AtomicUsize {
        unsafe { &(*base.cast::<Self>()).refs }
    }

    unsafe extern "system" fn add_ref(base: *mut CefBaseRefCounted) {
        unsafe { Self::refs(base) }.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "system" fn release(base: *mut CefBaseRefCounted) -> c_int {
        if unsafe { Self::refs(base) }.fetch_sub(1, Ordering::Release) != 1 {
            return 0;
        }
        fence(Ordering::Acquire);
        drop(unsafe { Box::from_raw(base.cast::<Self>()) });
        1
    }

    unsafe extern "system" fn has_one_ref(base: *mut CefBaseRefCounted) -> c_int {
        (unsafe { Self::refs(base) }.load(Ordering::Acquire) == 1).into()
    }

    unsafe extern "system" fn has_at_least_one_ref(base: *mut CefBaseRefCounted) -> c_int {
        (unsafe { Self::refs(base) }.load(Ordering::Acquire) >= 1).into()
    }
}

/// CEF 同步拷贝 缓冲区只需活过调用
pub struct BorrowedCefString {
    buf: Vec<u16>,
}

impl BorrowedCefString {
    pub fn new(s: &str) -> Self {
        Self {
            buf: s.encode_utf16().collect(),
        }
    }

    pub fn as_cef(&self) -> CefStringUtf16 {
        CefStringUtf16 {
            str_: self.buf.as_ptr() as *mut u16,
            length: self.buf.len(),
            dtor: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;
    use std::rc::Rc;

    const BASE: usize = 40;

    #[test]
    fn layouts_match_cef_91() {
        assert_eq!(size_of::<CefBaseRefCounted>(), BASE);
        assert_eq!(offset_of!(CefFrame, execute_java_script), BASE + 13 * 8);
        assert_eq!(offset_of!(CefFrame, get_identifier), BASE + 17 * 8);
        assert_eq!(offset_of!(CefFrame, get_url), BASE + 19 * 8);
        assert_eq!(offset_of!(CefV8Context, get_global), BASE + 4 * 8);
        assert_eq!(offset_of!(CefV8Value, is_string), BASE + 8 * 8);
        assert_eq!(offset_of!(CefV8Value, get_string_value), BASE + 19 * 8);
        assert_eq!(offset_of!(CefV8Value, set_value_bykey), BASE + 32 * 8);
    }

    #[test]
    fn an_object_lives_until_its_last_reference() {
        let data = Rc::new(());
        let task = Object::create(
            |base| CefTask {
                base,
                execute: None,
            },
            Rc::clone(&data),
        );
        let other = task.clone();
        drop(task);
        assert_eq!(Rc::strong_count(&data), 2);
        drop(unsafe { CefRef::take(other.into_raw()) });
        assert_eq!(Rc::strong_count(&data), 1);
    }
}
