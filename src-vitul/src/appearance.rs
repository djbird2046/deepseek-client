use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject, sel};
use objc2_foundation::{NSArray, NSNumber, NSObject, NSObjectProtocol, NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView,
};
use tauri::Url;

const SCRIPT: &str = include_str!("titlebar.js");

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct AppearanceHandler;

    unsafe impl NSObjectProtocol for AppearanceHandler {}

    unsafe impl WKScriptMessageHandler for AppearanceHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn receive(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            let (frame, page, body) =
                unsafe { (message.frameInfo(), message.webView(), message.body()) };
            if !unsafe { frame.isMainFrame() } {
                return;
            }
            let Some(page) = page else { return };
            let Some(current) = crate::webkit::page_url(&page) else {
                return;
            };
            let source = unsafe { frame.request() }
                .URL()
                .and_then(|url| url.absoluteString())
                .and_then(|url| url.to_string().parse::<Url>().ok());
            if current.scheme() != "https"
                || !source.is_some_and(|url| url.origin() == current.origin())
            {
                return;
            }

            let Ok(numbers) = body.downcast::<NSArray>() else {
                return;
            };
            let mut components = [0.0; 8];
            if numbers.count() != components.len() {
                return;
            }
            for (value, component) in numbers.iter().zip(&mut components) {
                let Ok(value) = value.downcast::<NSNumber>() else {
                    return;
                };
                *component = value.doubleValue();
            }
            let [lr, lg, lb, rr, rg, rb, split, shade] = components;
            if !components[..6]
                .iter()
                .all(|value| (0.0..=255.0).contains(value))
                || !(0.0..=1.0).contains(&split)
                || !(0.0..=1.0).contains(&shade)
            {
                return;
            }
            if let Some(window) = page.window() {
                let color = |rgb: [f64; 3]| rgb.map(|component| component * (1.0 - shade) / 255.0);
                crate::titlebar::apply_colors(
                    &window,
                    color([lr, lg, lb]),
                    color([rr, rg, rb]),
                    split,
                );
            }
        }
    }
);

pub(crate) fn install(page: &WKWebView) {
    if !page.respondsToSelector(sel!(evaluateJavaScript:inFrame:inContentWorld:completionHandler:))
    {
        return;
    }
    // Popups may inherit their opener's content controller. Register the isolated bridge once.
    let controller = unsafe { page.configuration().userContentController() };
    let source = NSString::from_str(SCRIPT);
    let world =
        unsafe { WKContentWorld::worldWithName(ns_string!("DeepSeek.Titlebar"), page.mtm()) };
    let installed = unsafe { controller.userScripts() }
        .iter()
        .any(|script| unsafe { script.source() }.isEqualToString(&source));
    unsafe {
        if !installed {
            let handler = AppearanceHandler::alloc(page.mtm()).set_ivars(());
            let handler: Retained<AppearanceHandler> = msg_send![super(handler), init];
            controller.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&*handler),
                &world,
                ns_string!("titlebarAppearance"),
            );
            controller.addUserScript(
                &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(page.mtm()),
                    &source,
                    WKUserScriptInjectionTime::AtDocumentEnd,
                    true,
                    &world,
                ),
            );
        }
        // A popup can already have begun loading when the application takes ownership of it.
        page.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &source, None, &world, None,
        );
    }
}
