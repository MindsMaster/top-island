use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CLSIDFromString, CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ShellExecuteW, AO_NONE,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::error::{Result, WinError};

fn custom_activator(aumid: &str) -> Option<String> {
    crate::appid::registry_value(aumid, "CustomActivator")
}

/// INotificationActivationCallback IID 53E31837-6600-4A81-9395-75CFFE746F94
/// interface 宏要求直接依赖 windows_core
#[repr(transparent)]
#[derive(Clone)]
struct NotificationActivationCallback(windows::core::IUnknown);

#[repr(C)]
struct NotificationActivationCallbackVtbl {
    base: windows::core::IUnknown_Vtbl,
    activate: unsafe extern "system" fn(
        this: *mut core::ffi::c_void,
        app_user_model_id: PCWSTR,
        invoked_args: PCWSTR,
        data: *const NOTIFICATION_USER_INPUT_DATA,
        count: u32,
    ) -> windows::core::HRESULT,
}

unsafe impl Interface for NotificationActivationCallback {
    type Vtable = NotificationActivationCallbackVtbl;
    const IID: windows::core::GUID =
        windows::core::GUID::from_u128(0x53E31837_6600_4A81_9395_75CFFE746F94);
}

impl NotificationActivationCallback {
    unsafe fn activate(&self, aumid: PCWSTR, invoked_args: PCWSTR) -> windows::core::HRESULT {
        unsafe { (self.vtable().activate)(self.as_raw(), aumid, invoked_args, std::ptr::null(), 0) }
    }
}

/// 仅占位 数据不转发
#[repr(C)]
struct NOTIFICATION_USER_INPUT_DATA {
    key: PCWSTR,
    value: PCWSTR,
}

/// ShellExecute 返回 32 及以下是错误码
fn shell_open(file: &str, params: Option<&str>) -> bool {
    let verb = HSTRING::from("open");
    let file = HSTRING::from(file);
    let params = params.map(HSTRING::from);
    let result = unsafe {
        ShellExecuteW(
            None,
            &verb,
            &file,
            params
                .as_ref()
                .map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    result.0 as usize > 32
}

pub fn activate_toast(aumid: &str, launch: &str, atype: &str) -> Result<()> {
    // 重复 CoInitializeEx 返回 S_FALSE 无害
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if atype.eq_ignore_ascii_case("protocol") && !launch.is_empty() {
        if shell_open(launch, None) {
            return Ok(());
        }
        eprintln!("[notify] protocol 直开失败，继续走激活链({aumid})");
    }

    if let Some(clsid) = custom_activator(aumid) {
        match unsafe { CLSIDFromString(&HSTRING::from(clsid.trim())) } {
            Ok(guid) => {
                let created = unsafe {
                    CoCreateInstance::<_, NotificationActivationCallback>(&guid, None, CLSCTX_ALL)
                };
                match created {
                    Ok(callback) => {
                        let hr = unsafe {
                            callback.activate(
                                PCWSTR(HSTRING::from(aumid).as_ptr()),
                                PCWSTR(HSTRING::from(launch).as_ptr()),
                            )
                        };
                        if hr.is_ok() {
                            return Ok(());
                        }
                        eprintln!("[notify] COM 激活回调返回失败({aumid}): {hr:?}");
                    }
                    Err(e) => {
                        eprintln!("[notify] 创建 toast activator 失败({aumid}, {clsid}): {e}")
                    }
                }
            }
            Err(e) => eprintln!("[notify] CustomActivator CLSID 非法({aumid}): {clsid}: {e}"),
        }
    }

    let manager = unsafe {
        CoCreateInstance::<_, IApplicationActivationManager>(
            &ApplicationActivationManager,
            None,
            CLSCTX_ALL,
        )
    };
    match manager {
        Ok(manager) => {
            let activated = unsafe {
                manager.ActivateApplication(&HSTRING::from(aumid), &HSTRING::from(launch), AO_NONE)
            };
            match activated {
                Ok(_) => return Ok(()),
                Err(e) => eprintln!("[notify] AAM 激活失败({aumid}): {e}"),
            }
        }
        Err(e) => eprintln!("[notify] 创建应用激活管理器失败: {e}"),
    }

    // explorer 找不到应用也算成功
    let app = format!(r"shell:AppsFolder\{aumid}");
    if crate::appid::shell_item(app.as_ref()).is_none() {
        return Err(WinError::api("唤起应用", format!("找不到 {aumid}")));
    }
    if !shell_open("explorer.exe", Some(&app)) {
        return Err(WinError::api("唤起应用", format!("打开 {app} 失败")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstalled_app_is_reported_as_failed() {
        assert!(activate_toast("top-island.test.no-such-app", "", "").is_err());
    }
}
