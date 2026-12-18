use std::{cell::Cell, ptr};

use block2::Block;
use objc2::{
    DefinedClass, MainThreadOnly, define_class,
    ffi::{OBJC_ASSOCIATION_RETAIN_NONATOMIC, objc_setAssociatedObject},
    msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{NSWindow, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{
    NSArray, NSError, NSObject, NSObjectProtocol, NSString, NSURL, NSURLErrorCancelled,
    NSURLErrorDomain, ns_string,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView,
};
use tauri::{TitleBarStyle, Url, WebviewWindow, WindowEvent};

use crate::{appearance, titlebar};

const CHAT_HOST: &str = "chat.deepseek.com";
static DELEGATE_KEY: u8 = 0;

pub(crate) fn is_chat(url: &Url) -> bool {
    is_https(url) && url.host_str() == Some(CHAT_HOST)
}

fn is_https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

pub(crate) fn stays_in_app(url: &Url) -> bool {
    if is_https(url) {
        return matches!(
            url.host_str(),
            Some(CHAT_HOST | "accounts.google.com" | "appleid.apple.com" | "account.apple.com")
        );
    }
    url.as_str() == "about:blank"
        || (url.scheme() == "blob"
            && url.origin().ascii_serialization() == "https://chat.deepseek.com")
}

pub(crate) fn is_blank(page: &WKWebView) -> bool {
    page_url(page).is_none_or(|url| url.scheme() == "about")
}

pub(crate) fn page_url(page: &WKWebView) -> Option<Url> {
    unsafe { page.URL() }
        .and_then(|url| url.absoluteString())
        .and_then(|url| url.to_string().parse::<Url>().ok())
}

pub(crate) fn shows_page_menu(url: &Url) -> bool {
    if url.scheme() == "about" {
        return false;
    }
    let path = url.path();
    let chat = path == "/" || path == "/a/chat" || path.starts_with("/a/chat/");
    !is_chat(url) || !chat
}

pub(crate) fn open_in_browser(url: &Url) {
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) else {
        return;
    };
    let workspace = NSWorkspace::sharedWorkspace();
    // Resolve the default browser before opening a URL with an app association.
    let https = NSURL::URLWithString(ns_string!("https://example.com/")).unwrap();
    if workspace
        .respondsToSelector(sel!(openURLs:withApplicationAtURL:configuration:completionHandler:))
        && let Some(browser) = workspace.URLForApplicationToOpenURL(&https)
    {
        workspace.openURLs_withApplicationAtURL_configuration_completionHandler(
            &NSArray::from_slice(&[&*url]),
            &browser,
            &NSWorkspaceOpenConfiguration::configuration(),
            None,
        );
        return;
    }
    workspace.openURL(&url);
}

struct NavigationState {
    original: Weak<ProtocolObject<dyn WKNavigationDelegate>>,
    current: Cell<*const WKNavigation>,
    popup: bool,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = NavigationState]
    struct NavigationDelegate;

    unsafe impl NSObjectProtocol for NavigationDelegate {}

    unsafe impl WKNavigationDelegate for NavigationDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, page: &WKWebView, action: &WKNavigationAction, handler: &Block<dyn Fn(WKNavigationActionPolicy)>) {
            // Keep embedded frames and their authentication or verification requests in WebKit.
            if unsafe { action.targetFrame().is_some_and(|frame| frame.isMainFrame()) } {
                let request = unsafe { action.request() };
                if let Some(url) = request.URL().and_then(|url| url.absoluteString())
                    .and_then(|url| url.to_string().parse::<Url>().ok())
                    && !stays_in_app(&url)
                {
                    if request.HTTPMethod().is_none_or(|method| method.isEqualToString(ns_string!("GET"))) {
                        open_in_browser(&url);
                    }
                    let close_popup = self.ivars().popup && is_blank(page);
                    handler.call((WKNavigationActionPolicy::Cancel,));
                    if close_popup && let Some(window) = page.window() {
                        window.close();
                    }
                    return;
                }
            }
            if let Some(original) = self.ivars().original.load() {
                unsafe { original.webView_decidePolicyForNavigationAction_decisionHandler(page, action, handler) };
            } else {
                handler.call((WKNavigationActionPolicy::Cancel,));
            }
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn start(&self, page: &WKWebView, navigation: Option<&WKNavigation>) {
            let state = self.ivars();
            state.current.set(navigation.map_or(ptr::null(), ptr::from_ref));
            titlebar::set_failed(page, false);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finish(&self, page: &WKWebView, navigation: Option<&WKNavigation>) {
            self.complete(page, navigation, false);
            if let Some(original) = self.ivars().original.load() {
                unsafe { original.webView_didFinishNavigation(page, navigation) };
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn fail_provisional(&self, page: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError) {
            self.fail(page, navigation, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn fail_committed(&self, page: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError) {
            self.fail(page, navigation, error);
        }
    }

    impl NavigationDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            let local: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            local || self.ivars().original.load().is_some_and(|original| original.respondsToSelector(selector))
        }

        #[unsafe(method_id(forwardingTargetForSelector:))]
        fn forward(&self, _selector: Sel) -> Option<Retained<AnyObject>> {
            // Keep Wry's response, download and page-load hooks connected.
            self.ivars().original.load().and_then(|original| {
                let object: &AnyObject = original.as_ref();
                unsafe { Retained::retain(ptr::from_ref(object).cast_mut()) }
            })
        }
    }
);

impl NavigationDelegate {
    fn fail(&self, page: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError) {
        let cancelled = error.domain().isEqualToString(unsafe { NSURLErrorDomain })
            && error.code() == NSURLErrorCancelled;
        self.complete(page, navigation, !cancelled);
    }

    fn complete(&self, page: &WKWebView, navigation: Option<&WKNavigation>, failed: bool) {
        let state = self.ivars();
        if state.current.get() != navigation.map_or(ptr::null(), ptr::from_ref) {
            return;
        }
        state.current.set(ptr::null());
        titlebar::set_failed(page, failed);
    }
}

pub(crate) fn install(window: &WebviewWindow, popup: bool) -> tauri::Result<()> {
    let fallback_window = window.clone();
    window.with_webview(move |native| {
        // These handles are valid on the main thread for this callback.
        let (page, window) = unsafe {
            (
                &*native.inner().cast::<WKWebView>(),
                &*native.ns_window().cast::<NSWindow>(),
            )
        };
        let Some(original) = (unsafe { page.navigationDelegate() }) else {
            return;
        };
        let mtm = window.mtm();
        let overlay = page.respondsToSelector(sel!(setObscuredContentInsets:));
        if !overlay {
            let _ = fallback_window.set_title_bar_style(TitleBarStyle::Transparent);
        }
        titlebar::install(window, page, overlay, popup);
        appearance::install(page);

        let delegate = NavigationDelegate::alloc(mtm).set_ivars(NavigationState {
            original: Weak::new(&original),
            current: Cell::new(ptr::null()),
            popup,
        });
        let delegate: Retained<NavigationDelegate> = unsafe { msg_send![super(delegate), init] };
        unsafe {
            // WKWebView's delegate property is weak. Wry separately retains its original delegate.
            objc_setAssociatedObject(
                ptr::from_ref::<AnyObject>(page).cast_mut(),
                ptr::from_ref(&DELEGATE_KEY).cast(),
                ptr::from_ref::<AnyObject>(&delegate).cast_mut(),
                OBJC_ASSOCIATION_RETAIN_NONATOMIC,
            );
            page.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        }
    })?;
    let resized = window.clone();
    window.on_window_event(move |event| {
        if matches!(
            event,
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
        ) {
            let _ = resized.with_webview(|native| {
                let window = unsafe { &*native.ns_window().cast::<NSWindow>() };
                titlebar::refresh(window);
            });
        }
    });
    Ok(())
}
