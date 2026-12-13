use std::sync::Mutex;
use tauri::Manager;

struct PowerKeepAwakeState {
    #[cfg(target_os = "windows")]
    inner: Mutex<WindowsPowerGuard>,
}

#[cfg(target_os = "windows")]
struct WindowsPowerGuard {
    handle: isize,
    active: bool,
}

#[cfg(target_os = "windows")]
impl WindowsPowerGuard {
    fn new() -> Self {
        Self {
            handle: 0,
            active: false,
        }
    }

    fn ensure_handle(&mut self) -> isize {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Power::PowerCreateRequest;
        use windows_sys::Win32::System::Threading::{
            POWER_REQUEST_CONTEXT_SIMPLE_STRING, POWER_REQUEST_CONTEXT_VERSION, REASON_CONTEXT,
        };

        if self.handle != 0 && self.handle != INVALID_HANDLE_VALUE {
            return self.handle;
        }

        let mut reason_utf16: Vec<u16> = "Streamify audio playback\0".encode_utf16().collect();
        let mut ctx: REASON_CONTEXT = unsafe { std::mem::zeroed() };
        ctx.Version = POWER_REQUEST_CONTEXT_VERSION;
        ctx.Flags = POWER_REQUEST_CONTEXT_SIMPLE_STRING;
        ctx.Reason.SimpleReasonString = reason_utf16.as_mut_ptr();

        let h = unsafe { PowerCreateRequest(&ctx as *const REASON_CONTEXT) };
        if h != 0 && h != INVALID_HANDLE_VALUE {
            self.handle = h;
        }
        self.handle
    }

    fn set_active(&mut self, playing: bool) {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Power::{
            PowerClearRequest, PowerRequestAwayModeRequired, PowerRequestExecutionRequired,
            PowerRequestSystemRequired, PowerSetRequest,
        };

        if self.active == playing {
            return;
        }

        let handle = self.ensure_handle();
        if handle != 0 && handle != INVALID_HANDLE_VALUE {
            unsafe {
                if playing {
                    // PowerRequestExecutionRequired חיוני ל-Windows 10/11 Modern Standby (S0ix):
                    // מאפשר למסך להיכבות כרגיל אך מונע מווינדוס להרדים את התהליך/רשת/אודיו.
                    PowerSetRequest(handle, PowerRequestExecutionRequired);
                    PowerSetRequest(handle, PowerRequestSystemRequired);
                    PowerSetRequest(handle, PowerRequestAwayModeRequired);
                } else {
                    PowerClearRequest(handle, PowerRequestExecutionRequired);
                    PowerClearRequest(handle, PowerRequestSystemRequired);
                    PowerClearRequest(handle, PowerRequestAwayModeRequired);
                }
            }
        }

        self.active = playing;
    }
}

#[cfg(target_os = "windows")]
impl Drop for WindowsPowerGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        if self.active {
            self.set_active(false);
        }
        if self.handle != 0 && self.handle != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = 0;
        }
    }
}

#[cfg(target_os = "windows")]
fn update_main_thread_execution_state(playing: bool) {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_AWAYMODE_REQUIRED, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    unsafe {
        if playing {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED);
        } else {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

#[tauri::command]
fn set_playback_keep_awake(
    playing: bool,
    app: tauri::AppHandle,
    state: tauri::State<'_, PowerKeepAwakeState>,
) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(mut guard) = state.inner.lock() {
            guard.set_active(playing);
        }
        let _ = app.run_on_main_thread(move || {
            update_main_thread_execution_state(playing);
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (playing, app, state);
    }
}

// פונקציית הכניסה הראשית ללוגיקה של האפליקציה
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PowerKeepAwakeState {
            #[cfg(target_os = "windows")]
            inner: Mutex::new(WindowsPowerGuard::new()),
        })
        .invoke_handler(tauri::generate_handler![set_playback_keep_awake])
        .setup(|app| {
            let window = app.get_window("main");
            if let Some(_window) = window {
                #[cfg(debug_assertions)]
                _window.open_devtools();
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}