//! Keeps a course in its frame on a Mac, both in Track's window and in the command-line runner's.

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_web_kit::{
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView,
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
            let whole_window = unsafe { action.targetFrame() }
                .is_some_and(|frame| unsafe { frame.isMainFrame() });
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
