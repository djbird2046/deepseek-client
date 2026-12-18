use std::sync::atomic::{AtomicU64, Ordering};

use objc2::{MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSApplication, NSMenu};
use objc2_foundation::{NSBundle, NSObjectProtocol, NSString};
use objc2_web_kit::WKWebView;
use tauri::{
    App, AppHandle, Manager, TitleBarStyle, Url, WebviewUrl, WebviewWindowBuilder,
    menu::{IconMenuItem, Menu, MenuEvent, NativeIcon, PredefinedMenuItem, Submenu},
    utils::config::WindowConfig,
    webview::{NewWindowFeatures, NewWindowResponse},
};

use crate::webkit;

const MAIN: &str = "main";
const HOME: &str = "home";
const BACK: &str = "back";
const FORWARD: &str = "forward";
const RELOAD: &str = "reload";
static NEXT_POPUP: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Labels {
    page: &'static str,
    home: &'static str,
    back: &'static str,
    forward: &'static str,
    reload: &'static str,
    pub(crate) more: &'static str,
    pub(crate) loading: &'static str,
    pub(crate) load_failed: &'static str,
}

pub(crate) fn labels() -> Labels {
    let language = NSBundle::mainBundle()
        .preferredLocalizations()
        .firstObject()
        .map(|language| language.to_string());
    match language.as_deref() {
        Some("zh-Hans") => Labels {
            page: "页面",
            home: "主页",
            back: "上一页",
            forward: "下一页",
            reload: "刷新",
            more: "更多页面操作",
            loading: "正在加载页面",
            load_failed: "加载失败，按 ⌘R 重试",
        },
        Some("zh-Hant") => Labels {
            page: "頁面",
            home: "首頁",
            back: "上一頁",
            forward: "下一頁",
            reload: "重新整理",
            more: "更多頁面操作",
            loading: "正在載入頁面",
            load_failed: "載入失敗，按 ⌘R 重試",
        },
        _ => Labels {
            page: "Page",
            home: "Home",
            back: "Back",
            forward: "Forward",
            reload: "Reload",
            more: "More page actions",
            loading: "Loading page",
            load_failed: "Couldn't load the page. Press ⌘R to retry.",
        },
    }
}

pub(crate) fn native_page_menu(mtm: MainThreadMarker) -> Option<Retained<NSMenu>> {
    NSApplication::sharedApplication(mtm)
        .mainMenu()?
        .itemWithTitle(&NSString::from_str(labels().page))?
        .submenu()
}

fn main_config(app: &AppHandle) -> Option<&WindowConfig> {
    app.config()
        .app
        .windows
        .iter()
        .find(|config| config.label == MAIN)
}

pub(crate) fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle();
    let labels = labels();
    let item = |id, title, icon, shortcut| {
        IconMenuItem::with_id_and_native_icon(handle, id, title, true, Some(icon), Some(shortcut))
    };
    let page = Submenu::with_items(
        handle,
        labels.page,
        true,
        &[
            &item(HOME, labels.home, NativeIcon::Home, "Cmd+Shift+H")?,
            &PredefinedMenuItem::separator(handle)?,
            &item(BACK, labels.back, NativeIcon::GoLeft, "Cmd+BracketLeft")?,
            &item(
                FORWARD,
                labels.forward,
                NativeIcon::GoRight,
                "Cmd+BracketRight",
            )?,
            &PredefinedMenuItem::separator(handle)?,
            &item(
                RELOAD,
                labels.reload,
                NativeIcon::RefreshFreestanding,
                "Cmd+R",
            )?,
        ],
    )?;
    let menu = Menu::default(handle)?;
    menu.insert(&page, 4)?;
    app.set_menu(menu)?;
    handle.run_on_main_thread(|| {
        let Some(menu) = MainThreadMarker::new().and_then(native_page_menu) else {
            return;
        };
        for item in menu.itemArray().iter() {
            if item.image().is_some() && item.respondsToSelector(sel!(setPreferredImageVisibility:))
            {
                // macOS 27 generally hides automatic menu images. AppKit defines Visible as 1.
                let _: () = unsafe { msg_send![&*item, setPreferredImageVisibility: 1isize] };
            }
        }
    })?;

    let config = main_config(handle).ok_or("missing the main window configuration")?;
    let WebviewUrl::External(home) = &config.url else {
        return Err("the main window requires a DeepSeek URL".into());
    };
    if !webkit::is_chat(home) {
        return Err("the main window URL must use https://chat.deepseek.com".into());
    }

    // Install navigation and loading handlers before opening the DeepSeek page.
    let blank_config = WindowConfig {
        url: blank_url(),
        ..config.clone()
    };
    let popup_app = handle.clone();
    let window = WebviewWindowBuilder::from_config(app, &blank_config)?
        .on_new_window(move |url, features| open_popup(&popup_app, url, features))
        .build()?;
    webkit::install(&window, false)?;
    window.navigate(home.clone())?;
    Ok(())
}

fn blank_url() -> WebviewUrl {
    WebviewUrl::External(Url::parse("about:blank").expect("valid blank page URL"))
}

fn open_popup(
    app: &AppHandle,
    url: Url,
    features: NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    if !webkit::stays_in_app(&url) {
        webkit::open_in_browser(&url);
        return NewWindowResponse::Deny;
    }

    let label = format!("popup-{}", NEXT_POPUP.fetch_add(1, Ordering::Relaxed));
    let popup_app = app.clone();
    // WebKit needs the opener's configuration for popup login flows.
    let window = WebviewWindowBuilder::new(app, label, blank_url())
        .title(&app.package_info().name)
        .inner_size(920.0, 720.0)
        .min_inner_size(480.0, 420.0)
        .window_features(features)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .on_new_window(move |url, features| open_popup(&popup_app, url, features))
        .build();

    match window {
        Ok(window) => match webkit::install(&window, true) {
            Ok(()) => NewWindowResponse::Create { window },
            Err(error) => {
                eprintln!("Failed to configure the popup: {error}");
                let _ = window.close();
                NewWindowResponse::Deny
            }
        },
        Err(error) => {
            eprintln!("Failed to create the popup: {error}");
            NewWindowResponse::Deny
        }
    }
}

pub(crate) fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    if !matches!(id, HOME | BACK | FORWARD | RELOAD) {
        return;
    }
    let main = app.get_webview_window(MAIN);
    let active = app
        .webview_windows()
        .into_values()
        .find(|window| window.is_focused().unwrap_or(false))
        .or_else(|| main.clone());
    let Some(window) = active else { return };
    let start_url = main_config(app).and_then(|config| match &config.url {
        WebviewUrl::External(url) => Some(url.clone()),
        _ => None,
    });

    if id == HOME {
        let main = main.as_ref().unwrap_or(&window);
        if let Some(url) = start_url.and_then(|url| url.join("/").ok())
            && let Err(error) = main.navigate(url)
        {
            eprintln!("Failed to open the DeepSeek homepage: {error}");
            return;
        }
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
        if main.label() != window.label() {
            let _ = window.close();
        }
        return;
    }

    let current_window = window.clone();
    let _ = window.with_webview(move |native| {
        // Tauri supplies the live WKWebView on the main thread.
        let page = unsafe { &*native.inner().cast::<WKWebView>() };
        match event.id().as_ref() {
            BACK => {
                unsafe { page.goBack() };
            }
            FORWARD => {
                unsafe { page.goForward() };
            }
            RELOAD if current_window.label() == MAIN && webkit::is_blank(page) => {
                if let Some(url) = start_url {
                    let _ = current_window.navigate(url);
                }
            }
            RELOAD => {
                unsafe { page.reload() };
            }
            _ => {}
        }
    });
}
