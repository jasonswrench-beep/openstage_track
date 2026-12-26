//! Keeps a course in its frame on a Mac and lets it use the focus there, both in Track's window and in the command-line
//! runner's.

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::ns_string;
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKWebView,
};
use tauri::Url;

/// Tauri's own object for the same job. It gets everything that is not handled here.
type Tauri = Retained<AnyObject>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Tauri]
    struct Navigation;

    impl Navigation {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            own || unsafe { msg_send![&**self.ivars(), respondsToSelector: selector] }
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forward(&self, _selector: Sel) -> *const AnyObject {
            &**self.ivars()
        }
    }

    unsafe impl NSObjectProtocol for Navigation {}

    unsafe impl WKNavigationDelegate for Navigation {
        /// Tauri's handler isn't told whether the window or a frame in it is about to move, so it can't tell a course
        /// that shows a web page in a frame from one that replaces Track's own page.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            view: &WKWebView,
            action: &WKNavigationAction,
            decide: &Block<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let frame = unsafe { action.targetFrame() };
            let whole_window = frame
                .as_ref()
                .is_some_and(|frame| unsafe { frame.isMainFrame() });
            if let Some(frame) = frame.filter(|_| !whole_window) {
                allow_focus(view, &frame);
            }
            let address = unsafe { action.request() }
                .URL()
                .and_then(|url| url.absoluteString())
                .and_then(|url| Url::parse(&url.to_string()).ok());
            if whole_window && !address.is_some_and(|url| crate::may_navigate(&url)) {
                decide.call((WKNavigationActionPolicy::Cancel,));
                return;
            }
            unsafe {
                msg_send![
                    &**self.ivars(),
                    webView: view,
                    decidePolicyForNavigationAction: action,
                    decisionHandler: decide
                ]
            }
        }
    }
);

/// Lets a course put the focus somewhere as soon as it loads, as it may in an LMS.
///
/// The course and Track's page have different addresses. WebKit then ignores `focus()` in the course's frame until the
/// learner has clicked or typed there. A script that a program runs in a frame counts as such an action, and WebKit
/// remembers it for the frame, also when the frame loads another page. So this runs a script that does nothing, before
/// the page loads.
fn allow_focus(view: &WKWebView, frame: &WKFrameInfo) {
    let mtm = MainThreadMarker::new().expect("WebKit calls this on the main thread");
    unsafe {
        view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            ns_string!("0"),
            Some(frame),
            &WKContentWorld::defaultClientWorld(mtm),
            None,
        );
    }
}

/// Call once for each view that shows a page of Track's own.
pub fn keep_page(main: &Retained<WKWebView>) {
    let mtm = MainThreadMarker::new().expect("Tauri runs this on the main thread");
    // SAFETY: Tauri sets this object when it makes the view and keeps it as long as the view.
    let navigation = unsafe { main.navigationDelegate() }.expect("Tauri sets a navigation handler");
    let navigation = mtm.alloc::<Navigation>().set_ivars(navigation.into());
    let navigation: Retained<Navigation> = unsafe { msg_send![super(navigation), init] };
    unsafe { main.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation))) };
    // The view holds this only weakly. There is one such view, so it may stay until the program ends.
    std::mem::forget(navigation);
}
