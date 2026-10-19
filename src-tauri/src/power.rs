//! 播放期间阻止系统进入睡眠/休眠（桌面平台适配）。
//!
//! - **Windows**：`SetThreadExecutionState`。该 API 设置的是**线程级**状态，
//!   必须在同一条长生命周期线程上成对开关，因此由播放进度 ticker 线程托管。
//!   开启时带 `ES_SYSTEM_REQUIRED` 阻止**系统睡眠**（不阻止息屏，音乐播放无需亮屏）。
//! - **macOS**：IOKit 电源断言 `IOPMAssertionCreateWithName`（PreventUserIdleSystemSleep）。
//! - 其他平台：空实现。

/// 开/关休眠抑制。Windows 下必须始终在同一条线程上调用（见模块注释）。
pub fn set_keep_awake(on: bool) {
    imp::set(on);
}

#[cfg(target_os = "windows")]
mod imp {
    use windows::Win32::System::Power::{
        ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };

    /// 开启：`ES_CONTINUOUS | ES_SYSTEM_REQUIRED`；关闭：恢复 `ES_CONTINUOUS`
    pub fn set(on: bool) {
        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        unsafe {
            let _ = SetThreadExecutionState(flags);
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::Mutex;

    use objc2_core_foundation::CFString;
    use objc2_io_kit::{
        IOPMAssertionCreateWithName, IOPMAssertionID, IOPMAssertionRelease, kIOPMAssertionLevelOn,
        kIOReturnSuccess,
    };

    /// 当前持有的断言 ID（0 表示未持有）
    static ASSERTION: Mutex<IOPMAssertionID> = Mutex::new(0);

    /// 断言类型：阻止用户空闲导致的系统睡眠
    const ASSERTION_TYPE: &str = "PreventUserIdleSystemSleep";
    /// 断言原因（能在 `pmset -g assertions` 里看到）
    const ASSERTION_REASON: &str = "飞牛音乐正在播放";

    pub fn set(on: bool) {
        let Ok(mut id) = ASSERTION.lock() else {
            return;
        };
        if on {
            if *id != 0 {
                return;
            }
            let kind = CFString::from_static_str(ASSERTION_TYPE);
            let reason = CFString::from_str(ASSERTION_REASON);
            let mut assertion: IOPMAssertionID = 0;
            let result = unsafe {
                IOPMAssertionCreateWithName(
                    Some(&kind),
                    kIOPMAssertionLevelOn,
                    Some(&reason),
                    &mut assertion,
                )
            };
            if result == kIOReturnSuccess {
                *id = assertion;
            } else {
                eprintln!("[power] 创建电源断言失败（IOReturn {result:#010x}）");
            }
        } else if *id != 0 {
            unsafe {
                IOPMAssertionRelease(*id);
            }
            *id = 0;
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    /// 其他平台暂不实现
    pub fn set(_on: bool) {}
}
