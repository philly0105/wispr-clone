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

pub fn restore_and_paste(handle: &WindowHandle, text: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::SetForegroundWindow};
        let hwnd = HWND(handle.0 as *mut core::ffi::c_void);
        let _ = unsafe { SetForegroundWindow(hwnd) };
        std::thread::sleep(std::time::Duration::from_millis(80));
    }

    let mut clipboard = arboard::Clipboard::new()?;
    clipboard.set_text(text)?;
    std::thread::sleep(std::time::Duration::from_millis(50));

    let mut enigo = Enigo::new(&Settings::default())?;
    enigo.key(Key::Control, Direction::Press)?;
    enigo.key(Key::Unicode('v'), Direction::Click)?;
    enigo.key(Key::Control, Direction::Release)?;

    Ok(())
}
