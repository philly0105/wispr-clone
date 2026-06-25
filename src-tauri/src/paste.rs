use anyhow::Result;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

/// Raw HWND value stored as isize so WindowHandle is Send.
pub struct WindowHandle(pub isize);

// Safe because HWND is just a pointer value used only on Windows.
unsafe impl Send for WindowHandle {}
unsafe impl Sync for WindowHandle {}

pub fn capture_foreground() -> WindowHandle {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let hwnd = unsafe { GetForegroundWindow() };
        WindowHandle(hwnd.0 as isize)
    }
    #[cfg(not(target_os = "windows"))]
    {
        WindowHandle(0)
    }
}

/// Raises the captured window to the foreground so synthesized input lands in it.
fn focus_window(handle: &WindowHandle) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
        };

        let target = HWND(handle.0 as *mut core::ffi::c_void);

        // Windows blocks background processes from raising another window unless we
        // share input state with whatever currently owns the foreground. Attach to
        // the *current foreground* thread (not the target), force focus, detach.
        unsafe {
            let our_thread = GetCurrentThreadId();
            let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let attached =
                fg_thread != 0 && fg_thread != our_thread && AttachThreadInput(our_thread, fg_thread, true).as_bool();
            let _ = SetForegroundWindow(target);
            if attached {
                let _ = AttachThreadInput(our_thread, fg_thread, false);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    #[cfg(not(target_os = "windows"))]
    let _ = handle;
}

/// Presses the Enter key in the captured window. Used when the user dictates the
/// command word "enter" instead of text to paste.
pub fn restore_and_press_enter(handle: &WindowHandle) -> Result<()> {
    focus_window(handle);
    let mut enigo = Enigo::new(&Settings::default())?;
    enigo.key(Key::Return, Direction::Click)?;
    Ok(())
}

/// Copies `text` to the system clipboard.
pub fn copy_text(text: &str) -> Result<()> {
    arboard::Clipboard::new()?.set_text(text)?;
    Ok(())
}

/// Pastes `text` into whichever window is currently focused.
pub fn paste_to_foreground(text: &str) -> Result<()> {
    let handle = capture_foreground();
    restore_and_paste(&handle, text)
}

pub fn restore_and_paste(handle: &WindowHandle, text: &str) -> Result<()> {
    focus_window(handle);

    let mut clipboard = arboard::Clipboard::new()?;
    // Preserve whatever the user had on the clipboard (text only).
    let previous = clipboard.get_text().ok();
    clipboard.set_text(text)?;
    std::thread::sleep(std::time::Duration::from_millis(50));

    let mut enigo = Enigo::new(&Settings::default())?;
    enigo.key(Key::Control, Direction::Press)?;
    enigo.key(Key::Unicode('v'), Direction::Click)?;
    enigo.key(Key::Control, Direction::Release)?;

    // Give the target app time to read the clipboard before restoring it.
    if let Some(prev) = previous {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let _ = clipboard.set_text(prev);
    }

    Ok(())
}
