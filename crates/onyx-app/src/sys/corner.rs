//! What stands at a window's top left corner and is not Onyx's: on an iPad
//! whose apps are in windows, the system's own close, minimize and zoom
//! buttons, which it lays over the app's content. A window that fills the
//! screen has none, and no other system lays any there but the Mac, whose
//! place is known (`shell.rs`, `TRAFFIC_W`).

use gpui::{px, size, Pixels, Size};

/// How far from the window's left edge and from its top what is there
/// reaches, past what the system keeps of the window at that edge: a row
/// begins after the one, a column under the other.
#[cfg(target_os = "ios")]
pub fn window_corner(window: &gpui::Window) -> Size<Pixels> {
    use objc2::encode::{Encode, Encoding};
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Insets {
        top: f64,
        left: f64,
        bottom: f64,
        right: f64,
    }
    unsafe impl Encode for Insets {
        const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING]);
    }

    // There from iPadOS 26, which brought the windows.
    let none = size(px(0.), px(0.));
    let Some(region) = AnyClass::get(c"UIViewLayoutRegion").filter(|_| super::is_pad()) else { return none };
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return none };
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else { return none };
    unsafe {
        let view = &*(handle.ui_view.as_ptr() as *const AnyObject);
        let safe: Insets = msg_send![view, safeAreaInsets];
        let kept = |axis: usize| -> Insets {
            let of: Retained<AnyObject> = msg_send![region, safeAreaLayoutRegionWithCornerAdaptation: axis];
            msg_send![view, edgeInsetsForLayoutRegion: &*of]
        };
        size(px((kept(1).left - safe.left).max(0.) as f32), px((kept(2).top - safe.top).max(0.) as f32))
    }
}

#[cfg(not(target_os = "ios"))]
pub fn window_corner(_: &gpui::Window) -> Size<Pixels> {
    size(px(0.), px(0.))
}
