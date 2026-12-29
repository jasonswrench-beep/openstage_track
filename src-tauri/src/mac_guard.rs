//! Keeps a course in its frame on a Mac, lets it use the focus there, and lets a lesson on another website reach Track,
//! both in Track's window and in the command-line runner's.

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    ns_string, NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential,
    NSURLProtectionSpace, NSURLSessionAuthChallengeDisposition,
};
use objc2_security::{SecCertificate, SecTrust};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKWebView,
};
use tauri::Url;

struct Parts {
    /// Tauri's own object for the same job. It gets everything that is not handled here. The windows that a course opens
    /// from Track's window have none.
    tauri: Option<Retained<AnyObject>>,
    /// The view shows a page of Track's own, which a course must not replace.
    is_own: bool,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    struct Navigation;

    impl Navigation {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            match &self.ivars().tauri {
                Some(tauri) => own || unsafe { msg_send![&**tauri, respondsToSelector: selector] },
                // WebKit does more by itself if nobody answers this, such as opening an email link in the mail program.
                None => own && selector != sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
            }
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forward(&self, _selector: Sel) -> *const AnyObject {
            self.ivars()
                .tauri
                .as_ref()
                .map_or(std::ptr::null(), Retained::as_ptr)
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
            let Parts { tauri, is_own } = self.ivars();
            let frame = unsafe { action.targetFrame() };
            let whole_window = *is_own
                && frame
                    .as_ref()
                    .is_some_and(|frame| unsafe { frame.isMainFrame() });
            if let Some(frame) = frame.filter(|_| *is_own && !whole_window) {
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
            // `responds` says no without Tauri's object, so WebKit doesn't come here then.
            let Some(tauri) = tauri else {
                decide.call((WKNavigationActionPolicy::Allow,));
                return;
            };
            unsafe {
                msg_send![
                    &**tauri,
                    webView: view,
                    decidePolicyForNavigationAction: action,
                    decisionHandler: decide
                ]
            }
        }

        /// WebKit lets no https page reach Track's server over plain http. So the server answers lessons on other
        /// websites over https, with a certificate that it made itself. Only that one is accepted here, and only from
        /// this computer. macOS checks all others as if this method were not there.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn identify(
            &self,
            _view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            answer: &Block<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            match track_itself(&challenge.protectionSpace()) {
                Some(credential) => answer.call((
                    NSURLSessionAuthChallengeDisposition::UseCredential,
                    Retained::as_ptr(&credential).cast_mut(),
                )),
                None => answer.call((
                    NSURLSessionAuthChallengeDisposition::RejectProtectionSpace,
                    std::ptr::null_mut(),
                )),
            }
        }
    }
);

/// What to answer if the server that shows its certificate is Track's own.
fn track_itself(server: &NSURLProtectionSpace) -> Option<Retained<NSURLCredential>> {
    let is_certificate =
        &*server.authenticationMethod() == unsafe { NSURLAuthenticationMethodServerTrust };
    if !is_certificate || server.host().to_string() != "127.0.0.1" {
        return None;
    }
    // SAFETY: Apple declares both methods with a SecTrustRef. The space keeps it for as long as this runs, and the
    // chain holds certificates only.
    unsafe {
        let trust: *mut SecTrust = msg_send![server, serverTrust];
        let trust = trust.as_ref()?;
        let chain = trust.certificate_chain()?;
        let shown = chain.cast_unchecked::<SecCertificate>().get(0)?.data();
        if Some(shown.as_bytes_unchecked()) != track_server::own_certificate() {
            return None;
        }
        msg_send![objc2::class!(NSURLCredential), credentialForTrust: trust]
    }
}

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
    let parts = Parts {
        tauri: Some(navigation.into()),
        is_own: true,
    };
    guard(main, parts, mtm);
}

/// Call once for each window that a course opens, so that a lesson there can reach Track too.
pub fn let_reach_track(opened: &WKWebView) {
    let mtm = MainThreadMarker::new().expect("WebKit and Tauri run this on the main thread");
    // SAFETY: If Tauri sets this object, it keeps it as long as the view.
    let navigation = unsafe { opened.navigationDelegate() };
    let parts = Parts {
        tauri: navigation.map(Into::into),
        is_own: false,
    };
    guard(opened, parts, mtm);
}

fn guard(view: &WKWebView, parts: Parts, mtm: MainThreadMarker) {
    let navigation = mtm.alloc::<Navigation>().set_ivars(parts);
    let navigation: Retained<Navigation> = unsafe { msg_send![super(navigation), init] };
    unsafe { view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation))) };
    // The view holds this only weakly. It is small and there are few such views, so it may stay until the program ends.
    std::mem::forget(navigation);
}
