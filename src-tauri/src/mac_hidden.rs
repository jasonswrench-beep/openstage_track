//! Lets a course run in a window that nobody sees on a Mac, for the command-line runner.
//!
//! A web view stops animations and says "hidden" to its page unless its window is on screen and not covered. A page gets
//! no focus unless its window is the one that hears the keyboard. So the window is on screen but fully transparent, and
//! says that it hears the keyboard while macOS leaves the keyboard where it is.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Imp, NSObjectProtocol, Sel};
use objc2::{msg_send, sel, ClassType};
use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification};
use objc2_foundation::{ns_string, NSActivityOptions, NSNotificationCenter, NSProcessInfo};
use objc2_web_kit::WKWebView;
use tauri::webview::PlatformWebview;

extern "C-unwind" fn yes(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

/// Makes every window of this program say that it hears the keyboard. Call it
/// before there is one.
///
/// The first version gave each window another class instead. On macOS 26, the
/// program then ended with "Assertion failed: (imp != NULL)" in Apple's
/// NSDynamicProperties.m, and that change of class is the likely cause.
pub fn windows_say_they_have_the_keyboard() {
    let method = NSWindow::class()
        .instance_method(sel!(isKeyWindow))
        .expect("every NSWindow has this");
    // SAFETY: NSWindow declares it without arguments and with a BOOL as the
    // answer, and nothing else in the runner has windows.
    unsafe {
        method.set_implementation(std::mem::transmute::<
            extern "C-unwind" fn(&'static AnyObject, Sel) -> Bool,
            Imp,
        >(yes));
    }
}

/// Call once for each window, before its page loads or soon after.
pub fn run_unseen(view: &PlatformWebview) -> Retained<WKWebView> {
    // SAFETY: On a Mac, Tauri's web view is a WKWebView in an NSWindow, and both live as long as Tauri's window.
    let (web, window) = unsafe {
        (
            Retained::retain(view.inner().cast::<WKWebView>()).expect("the window has a web view"),
            Retained::retain(view.ns_window().cast::<NSWindow>())
                .expect("the web view has a window"),
        )
    };

    window.setAlphaValue(0.0);
    window.setIgnoresMouseEvents(true);
    window.setHasShadow(false);
    window.setExcludedFromWindowsMenu(true);
    // On whichever desktop is shown, also beside a full-screen program.
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );

    // WebKit has no public way to say these two. If a later macOS lacks them, tests/app/check-runner.ts shows it.
    let detection = sel!(_setWindowOcclusionDetectionEnabled:);
    if web.respondsToSelector(detection) {
        let _: () = unsafe { msg_send![&*web, _setWindowOcclusionDetectionEnabled: false] };
    }
    const AUDIO: usize = 1;
    if web.respondsToSelector(sel!(_setPageMuted:)) {
        let _: () = unsafe { msg_send![&*web, _setPageMuted: AUDIO] };
    }

    window.orderFrontRegardless();
    window.makeFirstResponder(Some(&web));
    // The web view asks about the keyboard again when it hears this.
    unsafe {
        NSNotificationCenter::defaultCenter()
            .postNotificationName_object(NSWindowDidBecomeKeyNotification, Some(&window));
    }
    web
}

/// Keeps macOS from slowing down a program that shows nothing.
pub fn stay_awake() {
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiated,
        ns_string!("Testing a course"),
    );
    // It lasts until the program ends.
    std::mem::forget(activity);
}
