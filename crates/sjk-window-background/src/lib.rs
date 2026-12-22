//! The colour Windows fills a window with until the game draws in it, behind a safe API.
//!
//! winit registers its window class without a background brush, so a new window is white
//! from the moment it is shown to the first picture the graphics card presents: over a
//! second, as the device opens in between (`docs/client.md`, "The first world"). A class
//! brush is what Windows itself paints with while a window is being shown, before the
//! program has drawn anything.
//!
//! Elsewhere [`fill`] does nothing: there the first picture is what puts a window on
//! screen, or nobody has reported a flash.
//!
//! This crate is allowed `unsafe` (as sjk-gpu-memory is): the calls below are Win32 calls.

use raw_window_handle::HasWindowHandle;

/// The background [`fill`] gave a window; dropping it gives the window back what it had.
#[must_use = "the window loses its background when this is dropped"]
pub struct Background {
    #[cfg(windows)]
    window: windows::Win32::Foundation::HWND,
    #[cfg(windows)]
    brush: windows::Win32::Graphics::Gdi::HBRUSH,
    /// The class's brush before, 0 for none.
    #[cfg(windows)]
    before: usize,
}

/// Have Windows fill `window` with the sRGB colour `rgb` whenever it erases it, first when
/// it is shown: call it while the window is hidden. Every window of the same class gets
/// it. `None` where that is not possible, and everywhere but on Windows.
#[cfg(windows)]
pub fn fill(window: &impl HasWindowHandle, rgb: [u8; 3]) -> Option<Background> {
    use raw_window_handle::RawWindowHandle;
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};

    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let window = HWND(handle.hwnd.get() as *mut core::ffi::c_void);
    let [red, green, blue] = rgb;
    // SAFETY: any colour is valid; the brush is deleted when `Background` drops.
    let brush = unsafe { CreateSolidBrush(COLORREF(u32::from_le_bytes([red, green, blue, 0]))) };
    if brush.is_invalid() {
        return None;
    }
    // SAFETY: the borrowed handle keeps the window alive for this call, and the brush
    // outlives its place in the class: `Background` takes it out before deleting it.
    let before = unsafe { SetClassLongPtrW(window, GCLP_HBRBACKGROUND, brush.0 as isize) };
    Some(Background {
        window,
        brush,
        before,
    })
}

/// Nothing to do here: see the crate's description.
#[cfg(not(windows))]
pub fn fill(_window: &impl HasWindowHandle, _rgb: [u8; 3]) -> Option<Background> {
    None
}

#[cfg(windows)]
impl Drop for Background {
    fn drop(&mut self) {
        use windows::Win32::Graphics::Gdi::DeleteObject;
        use windows::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};
        // SAFETY: puts back the class's own value; on a window already gone the call only
        // fails.
        unsafe { SetClassLongPtrW(self.window, GCLP_HBRBACKGROUND, self.before as isize) };
        // SAFETY: the brush is ours and the class no longer names it.
        let _ = unsafe { DeleteObject(self.brush.into()) };
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use raw_window_handle::{RawWindowHandle, Win32WindowHandle, WindowHandle};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GCLP_HBRBACKGROUND, GetClassLongPtrW,
        LWA_ALPHA, RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, ShowWindow,
        WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        WS_POPUP,
    };
    use windows::core::w;

    /// Every message handled as Windows does by default, as winit leaves the erasing.
    extern "system" fn procedure(
        window: HWND,
        message: u32,
        wide: WPARAM,
        long: LPARAM,
    ) -> LRESULT {
        // SAFETY: the arguments are the ones Windows called with.
        unsafe { DefWindowProcW(window, message, wide, long) }
    }

    /// The middle pixel of a window shown for the first time, with [`fill`] or without. It
    /// must stand on a screen, as Windows paints none outside them: it is wholly
    /// transparent there, lets clicks through and takes no focus, so nobody notices it.
    fn shown(rgb: Option<[u8; 3]>) -> COLORREF {
        // SAFETY: plain window calls on this thread's own window, destroyed at the end.
        unsafe {
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: w!("sjk background test"),
                ..Default::default()
            };
            RegisterClassExW(&class);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                class.lpszClassName,
                None,
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA).unwrap();
            let raw = Win32WindowHandle::new((window.0 as isize).try_into().unwrap());
            let handle = WindowHandle::borrow_raw(RawWindowHandle::Win32(raw));
            let background = rgb.map(|rgb| fill(&handle, rgb).expect("a brush"));
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let context = GetDC(Some(window));
            let pixel = GetPixel(context, 32, 32);
            ReleaseDC(Some(window), context);
            drop(background);
            assert_eq!(GetClassLongPtrW(window, GCLP_HBRBACKGROUND), 0);
            DestroyWindow(window).unwrap();
            pixel
        }
    }

    /// `cargo test -p sjk-window-background -- --ignored --nocapture`: needs a desktop.
    #[test]
    #[ignore = "opens a window, a transparent one"]
    fn a_window_is_shown_in_its_colour_before_anything_is_drawn() {
        println!("without: {:06x} (blue, green, red)", shown(None).0);
        assert_eq!(shown(Some([33, 39, 53])), COLORREF(0x0035_2721));
    }
}
