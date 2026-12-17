//! The name and icon the title's window carries on the host, where the
//! launcher that started us asks for its own: `LARP_WINDOW_TITLE`, and
//! `LARP_WINDOW_ICON` (an .ico, or a program whose icon is taken). With
//! neither, the window is as the title made it.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, HICON};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn icon(file: &str, side: i32) -> Option<HICON> {
    // The call takes a path of MAX_PATH at most.
    let path = wide(file);
    if path.len() > 260 {
        return None;
    }
    let mut made: HICON = std::ptr::null_mut();
    // SAFETY: a NUL-ended path, and room for the one icon asked for.
    let n = unsafe { wm::PrivateExtractIconsW(path.as_ptr(), 0, side, side, &raw mut made, std::ptr::null_mut(), 1, 0) };
    (n == 1 && !made.is_null()).then_some(made)
}

/// On a top-level window this thread just created.
pub(super) fn dress(hwnd: HWND) {
    let asked = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    if let Some(title) = asked("LARP_WINDOW_TITLE") {
        // SAFETY: the window, and a NUL-ended text.
        unsafe { wm::SetWindowTextW(hwnd, wide(title.trim()).as_ptr()) };
    }
    if let Some(file) = asked("LARP_WINDOW_ICON") {
        for (which, metric) in [(wm::ICON_BIG, wm::SM_CXICON), (wm::ICON_SMALL, wm::SM_CXSMICON)] {
            // SAFETY: plain call.
            let side = unsafe { wm::GetSystemMetrics(metric) };
            match icon(&file, side) {
                // Past the title's own procedure, which need not pass it on.
                // SAFETY: the window, and an icon kept for as long as we run.
                Some(i) => unsafe {
                    wm::DefWindowProcW(hwnd, wm::WM_SETICON, which as usize, i as isize);
                },
                None => tracing::warn!(file, side, "LARP_WINDOW_ICON: no icon there"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_icon_comes_out_of_a_program_and_not_out_of_nothing() {
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(super::icon(&format!("{windows}\\explorer.exe"), 32).is_some());
        assert!(super::icon("C:\\no\\such\\file.exe", 32).is_none());
    }
}
