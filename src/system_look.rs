//! The system's appearance settings (macOS): light or dark, the accent color,
//! and the Accessibility display options, with a report when one changes.
//!
//! Iced pins the window's own appearance to the active theme, so Winit never
//! reports a system change (it only does for a window without one). This
//! module asks AppKit instead, and listens to the notifications that System
//! Settings sends.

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
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{SystemLook, TitlebarDoubleClick};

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
}

pub use imp::{current, install, set_document_edited, subscription, titlebar_double_click};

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
}
