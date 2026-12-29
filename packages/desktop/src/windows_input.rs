// Win32 delivers touchscreen pans separately from mouse and trackpad wheel input.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::*,
    UI::{HiDpi::GetDpiForWindow, Input::Touch::*, Shell::*, WindowsAndMessaging::*},
};

#[derive(Default)]
struct Pan {
    anchor: LPARAM,
    last_y: i16,
    remainder: f32,
}

pub fn install(window: &gpui::Window) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as HWND;
    // The platform backend reserves non-client space with an opaque titlebar
    // but only adds WS_CAPTION itself for dialogs.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if style & WS_CAPTION != WS_CAPTION {
            SetWindowLongW(hwnd, GWL_STYLE, (style | WS_CAPTION) as i32);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    // GC_PAN, GC_PAN_WITH_SINGLE_FINGER_VERTICALLY, GC_PAN_WITH_INERTIA
    let config = GESTURECONFIG {
        dwID: GID_PAN,
        dwWant: 1 | 2 | 16,
        dwBlock: 0,
    };
    unsafe {
        if SetGestureConfig(hwnd, 0, 1, &config, size_of::<GESTURECONFIG>() as u32) == 0 {
            return;
        }
        let state = Box::into_raw(Box::<Pan>::default());
        if SetWindowSubclass(hwnd, Some(input), 1, state as usize) == 0 {
            drop(Box::from_raw(state));
        }
    }
}

unsafe extern "system" fn input(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // One state per window, released on the final non-client destruction message.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(input), id);
            drop(Box::from_raw(data as *mut Pan));
        } else if msg == WM_GESTURE {
            let mut info = GESTUREINFO {
                cbSize: size_of::<GESTUREINFO>() as u32,
                ..Default::default()
            };
            if GetGestureInfo(lp as HGESTUREINFO, &mut info) != 0 && info.dwID == GID_PAN {
                CloseGestureInfoHandle(lp as HGESTUREINFO);
                let pos = info.ptsLocation;
                let dpi = GetDpiForWindow(hwnd).max(96) as f32;
                let state = &mut *(data as *mut Pan);
                if info.dwFlags & GF_BEGIN != 0 {
                    state.anchor = (pos.x as u16 as isize) | ((pos.y as isize) << 16);
                    state.remainder = 0.;
                } else {
                    // Keep inertia over the original list. A standard wheel notch is
                    // 120 units or three 20-DIP lines. Preserve fractional motion.
                    let units = (pos.y as f32 - state.last_y as f32) * 192. / dpi + state.remainder;
                    let delta = units.round() as i16;
                    state.remainder = units - delta as f32;
                    if delta != 0 {
                        PostMessageW(
                            hwnd,
                            WM_MOUSEWHEEL,
                            (delta as u16 as usize) << 16,
                            state.anchor,
                        );
                    }
                }
                state.last_y = pos.y;
                return 0;
            }
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

// InputPane is scoped to the top-level HWND. Ask again on a tap in an
// already-focused editor after the user has dismissed the keyboard.
pub fn show_keyboard(window: &gpui::Window) {
    use windows::{
        UI::ViewManagement::InputPane,
        Win32::{Foundation::HWND, System::WinRT::IInputPaneInterop},
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    if let Ok(factory) = windows::core::factory::<InputPane, IInputPaneInterop>() {
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        if let Ok(pane) = unsafe { factory.GetForWindow::<InputPane>(hwnd) } {
            let _ = pane.TryShow();
        }
    }
}
