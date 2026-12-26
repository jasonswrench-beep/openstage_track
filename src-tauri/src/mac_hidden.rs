//! Lets a course run in a window that nobody sees on a Mac, for the command-line runner.
//!
//! A web view stops animations and says "hidden" to its page unless its window is on screen and not covered. A page gets
//! no focus unless its window is the one that hears the keyboard. So the window is on screen but fully transparent, and
//! says that it hears the keyboard while macOS leaves the keyboard where it is.

use std::ffi::CStr;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, NSObjectProtocol, Sel};
use objc2::{msg_send, sel};
use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification};
use objc2_foundation::{ns_string, NSActivityOptions, NSNotificationCenter, NSProcessInfo};
use objc2_web_kit::WKWebView;
use tauri::webview::PlatformWebview;

const CLASS: &CStr = c"OpenStageTrackHiddenWindow";

extern "C" fn yes(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

extern "C" fn no(_: &AnyObject, _: Sel) -> Bool {
    Bool::NO
}

/// The class of Tauri's window, with other answers about the keyboard.
fn hidden_class(window: &AnyClass) -> &'static AnyClass {
    if let Some(class) = AnyClass::get(CLASS) {
        return class;
    }
    let mut class = ClassBuilder::new(CLASS, window).expect("the name is not taken");
    // SAFETY: NSWindow declares all of these without arguments and with a BOOL as the answer.
    unsafe {
        class.add_method(sel!(isKeyWindow), yes as extern "C" fn(_, _) -> _);
        class.add_method(sel!(canBecomeKeyWindow), no as extern "C" fn(_, _) -> _);
        class.add_method(sel!(canBecomeMainWindow), no as extern "C" fn(_, _) -> _);
    }
    class.register()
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
    // SAFETY: The new class adds no fields, so the window fits it.
    unsafe { AnyObject::set_class(&window, hidden_class(window.class())) };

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
