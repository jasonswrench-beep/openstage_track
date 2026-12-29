//! What a course expects of a browser and the Mac's web view leaves to the program: message boxes, and windows that close
//! themselves. WebView2 does this by itself. mac_guard.rs keeps a course in its frame.

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSTextField};
use objc2_foundation::{ns_string, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigationAction, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKUserContentController, WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};
use tauri::webview::PlatformWebview;

use crate::mac_guard::{keep_page, let_reach_track};

struct Parts {
    /// Tauri's own object for the same job. It gets everything that is not handled here.
    tauri: Retained<AnyObject>,
    /// Track's own web view, as opposed to one in a window that a course opened.
    main: Retained<WKWebView>,
}

impl Parts {
    fn answers(&self, selector: Sel) -> bool {
        unsafe { msg_send![&*self.tauri, respondsToSelector: selector] }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    struct Windows;

    impl Windows {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            own || self.ivars().answers(selector)
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forward(&self, _selector: Sel) -> *const AnyObject {
            &*self.ivars().tauri
        }
    }

    unsafe impl NSObjectProtocol for Windows {}

    unsafe impl WKUIDelegate for Windows {
        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            _view: &WKWebView,
            message: &NSString,
            _frame: &WKFrameInfo,
            done: &Block<dyn Fn()>,
        ) {
            message_box(self.mtm(), message, false).runModal();
            done.call(());
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _view: &WKWebView,
            message: &NSString,
            _frame: &WKFrameInfo,
            answer: &Block<dyn Fn(Bool)>,
        ) {
            let choice = message_box(self.mtm(), message, true).runModal();
            answer.call((Bool::new(choice == NSAlertFirstButtonReturn),));
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _view: &WKWebView,
            message: &NSString,
            text: Option<&NSString>,
            _frame: &WKFrameInfo,
            answer: &Block<dyn Fn(*mut NSString)>,
        ) {
            let mtm = self.mtm();
            let field = NSTextField::textFieldWithString(text.unwrap_or(ns_string!("")), mtm);
            field.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(260.0, 24.0)));
            // SAFETY: a label is a string.
            unsafe { msg_send![&*field, setAccessibilityLabel: message] }
            let question = message_box(mtm, message, true);
            question.setAccessoryView(Some(&field));
            question.window().setInitialFirstResponder(Some(&field));
            if question.runModal() == NSAlertFirstButtonReturn {
                answer.call((Retained::as_ptr(&field.stringValue()).cast_mut(),));
            } else {
                answer.call((std::ptr::null_mut(),));
            }
        }

        /// Tauri would allow this without asking. macOS asks only once for all of Track, and a course is not trusted.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn microphone_or_camera(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            decide: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            decide.call((WKPermissionDecision::Prompt,));
        }

        /// Tauri makes the window. This makes message boxes and `close()` work in it too.
        ///
        /// The window starts with a copy of the main view's settings, and so with the scripts that Tauri gives to its
        /// own pages. One of them turns `confirm` into a request to Tauri, and answering a request from a view that
        /// Tauri didn't make crashes the program. A course must not have those scripts anyway.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn open_window(
            &self,
            view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            unsafe {
                configuration.setUserContentController(&WKUserContentController::new(self.mtm()));
            }
            let opened: Option<Retained<WKWebView>> = unsafe {
                msg_send![
                    &*self.ivars().tauri,
                    webView: view,
                    createWebViewWithConfiguration: configuration,
                    forNavigationAction: action,
                    windowFeatures: features
                ]
            };
            if let Some(opened) = &opened {
                unsafe { opened.setUIDelegate(Some(ProtocolObject::from_ref(self))) };
                let_reach_track(opened);
            }
            opened
        }

        #[unsafe(method(webViewDidClose:))]
        fn close_window(&self, view: &WKWebView) {
            if std::ptr::eq(view, &*self.ivars().main) {
                return;
            }
            if let Some(window) = view.window() {
                window.close();
            }
        }
    }
);

/// A box that shows a course's words as plain text, and says whose they are.
fn message_box(mtm: MainThreadMarker, message: &NSString, cancel: bool) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(ns_string!("Message from the course"));
    alert.setInformativeText(message);
    alert.addButtonWithTitle(ns_string!("OK"));
    if cancel {
        alert.addButtonWithTitle(ns_string!("Cancel"));
    }
    alert
}

/// Call once, when the window has been made.
pub fn set_up(view: PlatformWebview) {
    let mtm = MainThreadMarker::new().expect("Tauri runs this on the main thread");
    // SAFETY: On a Mac, Tauri's web view is a WKWebView, and it lives as long as the window.
    let main = unsafe { Retained::retain(view.inner().cast::<WKWebView>()) };
    let main = main.expect("the window has a web view");

    // SAFETY: Tauri sets both objects when it makes the view and keeps them as long as the view.
    let windows = unsafe { main.UIDelegate() }.expect("Tauri sets a window handler");
    let windows = mtm.alloc::<Windows>().set_ivars(Parts {
        tauri: windows.into(),
        main: main.clone(),
    });
    let windows: Retained<Windows> = unsafe { msg_send![super(windows), init] };
    unsafe { main.setUIDelegate(Some(ProtocolObject::from_ref(&*windows))) };

    // The view holds this only weakly. Track has one window, so it may stay until the program ends.
    std::mem::forget(windows);
    keep_page(&main);
}
