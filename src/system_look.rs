//! The system's appearance settings (macOS): light or dark, the accent color,
//! and the Accessibility display options, with a report when one changes.
//!
//! Iced pins the window's own appearance to the active theme, so Winit never
//! reports a system change (it only does for a window without one). This
//! module asks AppKit instead, and listens to the notifications that System
//! Settings sends. On Windows it also tints the native DWM title bar to match
//! the active theme.

use iced::Color;

/// What the system asks apps to look like now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SystemLook {
    pub dark: bool,
    /// The accent color picked in System Settings; `None` where there is none.
    pub accent: Option<Color>,
    /// Accessibility → Reduce motion.
    pub reduce_motion: bool,
    /// Accessibility → Reduce transparency.
    pub reduce_transparency: bool,
    /// Accessibility → Increase contrast.
    pub increase_contrast: bool,
}

/// What a double click on the title bar does (System Settings → Desktop &
/// Dock).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlebarDoubleClick {
    Zoom,
    Minimize,
    Nothing,
}

impl TitlebarDoubleClick {
    /// The value of the `AppleActionOnDoubleClick` default. Anything unknown
    /// or unset zooms, as macOS does out of the box.
    pub fn from_default(value: Option<&str>) -> Self {
        match value {
            Some("Minimize") => TitlebarDoubleClick::Minimize,
            Some("None") => TitlebarDoubleClick::Nothing,
            _ => TitlebarDoubleClick::Zoom,
        }
    }
}

/// Packs an opaque `Color` into a Win32 `COLORREF` (`0x00BBGGRR`).
pub fn colorref(color: Color) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    byte(color.r) | (byte(color.g) << 8) | (byte(color.b) << 16)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{SystemLook, TitlebarDoubleClick};
    use futures::stream::{self, BoxStream, StreamExt};
    use iced::Color;
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSColor, NSColorSpace, NSSystemColorsDidChangeNotification, NSWorkspace,
        NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
    };
    use objc2_foundation::{
        ns_string, NSDistributedNotificationCenter, NSNotification, NSNotificationCenter,
        NSNotificationSuspensionBehavior, NSString, NSUserDefaults,
    };
    use std::cell::RefCell;
    use std::sync::{Mutex, OnceLock};
    use tokio::sync::mpsc::{self, Receiver, Sender};

    struct Channel {
        sender: Sender<()>,
        receiver: Mutex<Option<Receiver<()>>>,
    }

    static CHANNEL: OnceLock<Channel> = OnceLock::new();

    thread_local! {
        /// The notification centers do not retain their observer.
        static OBSERVER: RefCell<Option<Retained<LookObserver>>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and LookObserver
        // does not implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "RmdvLookObserver"]
        struct LookObserver;

        impl LookObserver {
            #[unsafe(method(rmdvLookChanged:))]
            fn look_changed(&self, _notification: &NSNotification) {
                if let Some(channel) = CHANNEL.get() {
                    // One waiting report is enough: the reader asks for the
                    // look as it is then.
                    let _ = channel.sender.try_send(());
                }
            }
        }
    );

    fn default_string(key: &NSString) -> Option<String> {
        NSUserDefaults::standardUserDefaults()
            .stringForKey(key)
            .map(|value| value.to_string())
    }

    pub fn current() -> SystemLook {
        // The stored setting, not an NSAppearance: the notification arrives
        // before the app's effective appearance follows.
        let dark = default_string(ns_string!("AppleInterfaceStyle"))
            .is_some_and(|style| style.eq_ignore_ascii_case("dark"));
        let workspace = NSWorkspace::sharedWorkspace();
        SystemLook {
            dark,
            accent: accent(),
            reduce_motion: workspace.accessibilityDisplayShouldReduceMotion(),
            reduce_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
            increase_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        }
    }

    fn accent() -> Option<Color> {
        let color =
            NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let channel = |v: f64| (v as f32).clamp(0.0, 1.0);
        Some(Color::from_rgb(
            channel(color.redComponent() as f64),
            channel(color.greenComponent() as f64),
            channel(color.blueComponent() as f64),
        ))
    }

    pub fn titlebar_double_click() -> TitlebarDoubleClick {
        TitlebarDoubleClick::from_default(
            default_string(ns_string!("AppleActionOnDoubleClick")).as_deref(),
        )
    }

    /// Listen for changes, once, on the main thread. Unit tests construct
    /// `App` off it and skip this.
    pub fn install() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if OBSERVER.with(|slot| slot.borrow().is_some()) {
            return;
        }
        CHANNEL.get_or_init(|| {
            let (sender, receiver) = mpsc::channel(1);
            Channel {
                sender,
                receiver: Mutex::new(Some(receiver)),
            }
        });
        let this = LookObserver::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's `init` has this signature.
        let observer: Retained<LookObserver> = unsafe { msg_send![super(this), init] };
        let selector = sel!(rmdvLookChanged:);
        // SAFETY: the observer implements the selector with one notification
        // argument, and `OBSERVER` keeps it alive for the process's lifetime.
        unsafe {
            // Delivered at once: by default a background app gets it only
            // when it comes to the front, and its window would stay dark
            // beside light ones.
            NSDistributedNotificationCenter::defaultCenter()
                .addObserver_selector_name_object_suspensionBehavior(
                    &observer,
                    selector,
                    Some(ns_string!("AppleInterfaceThemeChangedNotification")),
                    None,
                    NSNotificationSuspensionBehavior::DeliverImmediately,
                );
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &observer,
                selector,
                Some(NSSystemColorsDidChangeNotification),
                None,
            );
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(
                    &observer,
                    selector,
                    Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                    None,
                );
        }
        OBSERVER.with(|slot| *slot.borrow_mut() = Some(observer));
    }

    pub fn subscription() -> iced::Subscription<()> {
        if CHANNEL.get().is_some() {
            iced::Subscription::run(events)
        } else {
            iced::Subscription::none()
        }
    }

    fn events() -> BoxStream<'static, ()> {
        let receiver = CHANNEL
            .get()
            .and_then(|channel| channel.receiver.lock().ok()?.take());
        match receiver {
            Some(receiver) => stream::unfold(receiver, |mut receiver| async {
                receiver.recv().await.map(|()| ((), receiver))
            })
            .boxed(),
            None => stream::empty().boxed(),
        }
    }

    /// Mark the window's close button with the dot of an edited document.
    pub fn set_document_edited(window: &dyn iced::window::Window, edited: bool) {
        use iced::window::raw_window_handle::RawWindowHandle;
        if MainThreadMarker::new().is_none() {
            return;
        }
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return;
        };
        // SAFETY: winit's AppKit handle points at the window's live content
        // view, and we are on the main thread.
        let view = unsafe { appkit.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
        if let Some(window) = view.window() {
            window.setDocumentEdited(edited);
        }
    }

    pub fn set_titlebar_colors(
        _window: &dyn iced::window::Window,
        _caption: Color,
        _text: Color,
        _border: Color,
        _dark: bool,
    ) {
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{SystemLook, TitlebarDoubleClick};
    use iced::Color;

    pub fn current() -> SystemLook {
        SystemLook {
            dark: dark_light::detect() == dark_light::Mode::Dark,
            ..SystemLook::default()
        }
    }

    pub fn titlebar_double_click() -> TitlebarDoubleClick {
        TitlebarDoubleClick::Zoom
    }

    pub fn install() {}

    /// Iced reports the desktop's light/dark switch on Linux and Windows.
    pub fn subscription() -> iced::Subscription<()> {
        iced::system::theme_changes().map(|_| ())
    }

    pub fn set_document_edited(_window: &dyn iced::window::Window, _edited: bool) {}

    /// Tints the native Windows caption bar, title text, and 1 px frame border
    /// via DWM to match the active theme. On Windows 10 the color attributes
    /// are unsupported and safely ignored while dark/light mode still applies.
    #[cfg(windows)]
    pub fn set_titlebar_colors(
        window: &dyn iced::window::Window,
        caption: Color,
        text: Color,
        border: Color,
        dark: bool,
    ) {
        use iced::window::raw_window_handle::RawWindowHandle;

        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut std::ffi::c_void,
                attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_TEXT_COLOR: u32 = 36;

        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        let hwnd = win32.hwnd.get() as *mut std::ffi::c_void;
        let dark_mode: i32 = i32::from(dark);
        let caption_rgb = super::colorref(caption);
        let text_rgb = super::colorref(text);
        let border_rgb = super::colorref(border);

        // SAFETY: `hwnd` is Winit's live Win32 window handle on the UI thread,
        // and each pointer/byte-length pair matches its documented DWM input.
        unsafe {
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_mode as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
            if hr < 0 {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                    (&dark_mode as *const i32).cast(),
                    std::mem::size_of::<i32>() as u32,
                );
            }
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&caption_rgb as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&text_rgb as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_rgb as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    #[cfg(not(windows))]
    pub fn set_titlebar_colors(
        _window: &dyn iced::window::Window,
        _caption: Color,
        _text: Color,
        _border: Color,
        _dark: bool,
    ) {
    }
}

pub use imp::{
    current, install, set_document_edited, set_titlebar_colors, subscription, titlebar_double_click,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_double_click_follows_the_system_default() {
        use TitlebarDoubleClick::*;
        assert_eq!(TitlebarDoubleClick::from_default(None), Zoom);
        assert_eq!(TitlebarDoubleClick::from_default(Some("Maximize")), Zoom);
        assert_eq!(TitlebarDoubleClick::from_default(Some("Fill")), Zoom);
        assert_eq!(
            TitlebarDoubleClick::from_default(Some("Minimize")),
            Minimize
        );
        assert_eq!(TitlebarDoubleClick::from_default(Some("None")), Nothing);
    }

    #[test]
    fn colorref_packs_rgb_in_bgr_byte_order() {
        let tokyo_bg = Color::from_rgb(36.0 / 255.0, 40.0 / 255.0, 59.0 / 255.0);
        assert_eq!(colorref(tokyo_bg), 0x003B_2824);
        assert_eq!(colorref(Color::BLACK), 0x0000_0000);
        assert_eq!(colorref(Color::WHITE), 0x00FF_FFFF);
    }
}
