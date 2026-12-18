use std::{cell::Cell, ffi::c_void, ptr};

use objc2::{
    ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions as Resize, NSButton, NSCellImagePosition, NSColor, NSEvent, NSFont,
    NSImage, NSLayoutAttribute, NSResponder, NSTextAlignment, NSTextField,
    NSTitlebarAccessoryViewController, NSTitlebarSeparatorStyle, NSView, NSWindow, NSWindowButton,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSEdgeInsets, NSKeyValueObservingOptions, NSNumber, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    ns_string,
};
use objc2_quartz_core::{CAKeyframeAnimation, CALayer, CAMediaTiming, CATransaction};
use objc2_web_kit::WKWebView;

const BAND_HEIGHT: f64 = 32.0;
const BUTTON_SIZE: f64 = 28.0;
const BUTTON_MARGIN: f64 = 10.0;
const RESIZE_MARGIN: f64 = 5.0;
const INDICATOR_WIDTH: f64 = 36.0;

struct TitlebarState {
    page: Retained<WKWebView>,
    more: Retained<NSButton>,
    indicator: Retained<NSView>,
    dots: [Retained<CALayer>; 3],
    error: Retained<NSTextField>,
    sidebar: Retained<CALayer>,
    overlay: bool,
    popup: bool,
    split: Cell<f64>,
    inset: Cell<f64>,
    failed: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TitlebarState]
    struct Titlebar;

    impl Titlebar {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.and_then(|hit| self.view_for_click(point, hit))
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool { true }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.performWindowDragWithEvent(event);
            }
        }

        #[unsafe(method(showPageMenu:))]
        fn show_page_menu(&self, _sender: &AnyObject) {
            let Some(menu) = crate::desktop::native_page_menu(self.mtm()) else { return };
            menu.update();
            let button = &self.ivars().more;
            let x = button.bounds().size.width - menu.size().width;
            menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(x, -3.0), Some(button));
        }

        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn page_changed(&self, _key: Option<&NSString>, _object: Option<&AnyObject>,
                        _change: Option<&AnyObject>, _context: *mut c_void) {
            self.refresh();
        }
    }
);

impl Drop for Titlebar {
    fn drop(&mut self) {
        for key in [ns_string!("URL"), ns_string!("loading")] {
            unsafe { self.ivars().page.removeObserver_forKeyPath(self, key) };
        }
    }
}

impl Titlebar {
    fn view_for_click(&self, point: NSPoint, hit: Retained<NSView>) -> Option<Retained<NSView>> {
        let more: &NSView = &self.ivars().more;
        if ptr::eq(&*hit, more) {
            return Some(hit);
        }

        let (window, parent) = self.window().zip(unsafe { self.superview() })?;
        if !self.ivars().overlay || window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return None;
        }
        let location = self.convertPoint_fromView(point, Some(&parent));
        let bounds = self.bounds();
        if location.x < RESIZE_MARGIN
            || location.x > bounds.size.width - RESIZE_MARGIN
            || location.y > bounds.size.height - RESIZE_MARGIN
        {
            return None;
        }
        // Leave the resize border and the three native window buttons available to AppKit.
        let over_traffic_light = [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ]
        .into_iter()
        .filter_map(|kind| window.standardWindowButton(kind))
        .any(|button| {
            let location = button.convertPoint_fromView(point, Some(&parent));
            !button.isHiddenOrHasHiddenAncestor() && button.mouse_inRect(location, button.bounds())
        });
        let band: &NSView = self;
        (!over_traffic_light)
            .then(|| unsafe { Retained::retain(ptr::from_ref(band).cast_mut()) })
            .flatten()
    }

    fn refresh(&self) {
        let Some(window) = self.window() else { return };
        let state = self.ivars();
        let loading = unsafe { state.page.isLoading() };
        let failed = state.failed.get() && !loading;
        let more = failed
            || state.popup
            || crate::webkit::page_url(&state.page)
                .is_some_and(|url| crate::webkit::shows_page_menu(&url));
        state.more.setHidden(!more);
        state.error.setHidden(!failed);
        if state.indicator.isHidden() == loading {
            state.indicator.setHidden(!loading);
            self.animate_dots(loading);
        }
        if !state.overlay {
            return;
        }

        let Some(content) = window.contentView() else {
            return;
        };
        let bounds = content.bounds();
        let full_screen = window.styleMask().contains(NSWindowStyleMask::FullScreen);
        let height = if full_screen {
            BAND_HEIGHT
        } else {
            bar_height(&window)
        };
        let visible = !full_screen || more || loading;
        self.setHidden(!visible);
        self.setFrame(top_band(bounds, height));
        self.resize_sidebar();

        let top = if visible { height } else { 0.0 };
        if state.inset.replace(top) != top {
            let insets = NSEdgeInsets {
                top,
                left: 0.0,
                bottom: 0.0,
                right: 0.0,
            };
            // This view is only installed in overlay mode when WebKit supports the selector.
            let _: () = unsafe { msg_send![&state.page, setObscuredContentInsets: insets] };
        }
    }

    fn animate_dots(&self, loading: bool) {
        let animated =
            loading && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        for (index, dot) in self.ivars().dots.iter().enumerate() {
            dot.removeAllAnimations();
            dot.setOpacity(if animated { 0.3 } else { 0.7 });
            if animated {
                let mut opacities = [0.3; 7];
                opacities[index * 2 + 1] = 0.95;
                let values = opacities.map(NSNumber::numberWithDouble);
                let values = values.each_ref().map(|number| -> &AnyObject { number });
                let pulse = CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("opacity")));
                unsafe { pulse.setValues(Some(&NSArray::from_slice(&values))) };
                pulse.setDuration(1.6);
                pulse.setRepeatCount(f32::INFINITY);
                dot.addAnimation_forKey(&pulse, Some(ns_string!("loadingPulse")));
            }
        }
    }

    fn resize_sidebar(&self) {
        let bounds = self.bounds();
        let width = bounds.size.width * self.ivars().split.get();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.ivars().sidebar.setFrame(NSRect::new(
            bounds.origin,
            NSSize::new(width, bounds.size.height),
        ));
        CATransaction::commit();
    }
}

fn bar_height(window: &NSWindow) -> f64 {
    let layout = window.contentLayoutRect();
    let height = window.frame().size.height - layout.origin.y - layout.size.height;
    if height > 0.0 { height } else { BAND_HEIGHT }
}

fn top_band(bounds: NSRect, height: f64) -> NSRect {
    let origin = NSPoint::new(
        bounds.origin.x,
        bounds.origin.y + bounds.size.height - height,
    );
    NSRect::new(origin, NSSize::new(bounds.size.width, height))
}

fn centered(width: f64, height: f64, size: NSSize) -> NSRect {
    NSRect::new(
        NSPoint::new((width - size.width) / 2.0, (height - size.height) / 2.0),
        size,
    )
}

fn find_in(window: &NSWindow) -> Option<Retained<Titlebar>> {
    window
        .contentView()
        .and_then(|content| {
            content
                .subviews()
                .iter()
                .find_map(|view| view.downcast::<Titlebar>().ok())
        })
        .or_else(|| {
            window
                .titlebarAccessoryViewControllers()
                .iter()
                .find_map(|accessory| accessory.view().downcast::<Titlebar>().ok())
        })
}

pub(crate) fn refresh(window: &NSWindow) {
    if let Some(bar) = find_in(window) {
        bar.refresh();
    }
}

pub(crate) fn set_failed(page: &WKWebView, failed: bool) {
    if let Some(bar) = page.window().and_then(|window| find_in(&window))
        && bar.ivars().failed.replace(failed) != failed
    {
        bar.refresh();
    }
}

pub(crate) fn apply_colors(window: &NSWindow, left: [f64; 3], right: [f64; 3], split: f64) {
    let Some(bar) = find_in(window) else { return };
    let state = bar.ivars();
    let color = |[r, g, b]: [f64; 3]| NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
    let ink = |[r, g, b]: [f64; 3]| {
        let shade = if 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.5 {
            0.96
        } else {
            0.12
        };
        color([shade; 3])
    };
    let middle = if split > 0.5 && state.overlay {
        left
    } else {
        right
    };
    let foreground = ink(middle);
    state.error.setTextColor(Some(&foreground));
    state.more.setContentTintColor(Some(&ink(right)));
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    for dot in &state.dots {
        dot.setBackgroundColor(Some(&foreground.CGColor()));
    }
    if let Some(layer) = bar.layer().filter(|_| state.overlay) {
        layer.setBackgroundColor(Some(&color(right).CGColor()));
        state
            .sidebar
            .setBackgroundColor(Some(&color(left).CGColor()));
        state.split.set(split);
        bar.resize_sidebar();
    } else {
        window.setBackgroundColor(Some(&color(right)));
    }
    CATransaction::commit();
}

pub(crate) fn install(window: &NSWindow, page: &WKWebView, overlay: bool, popup: bool) {
    let Some(content) = window.contentView() else {
        return;
    };
    if window.respondsToSelector(sel!(setTitlebarSeparatorStyle:)) {
        window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    }
    let mtm = window.mtm();
    let frame = if overlay {
        top_band(content.bounds(), bar_height(window))
    } else {
        NSRect::new(NSPoint::ZERO, NSSize::new(300.0, BAND_HEIGHT))
    };
    let NSSize { width, height } = frame.size;
    let labels = crate::desktop::labels();
    let label = NSString::from_str(labels.more);
    let more = NSButton::initWithFrame(
        NSButton::alloc(mtm),
        NSRect::new(
            NSPoint::new(
                width - BUTTON_SIZE - BUTTON_MARGIN,
                (height - BUTTON_SIZE) / 2.0,
            ),
            NSSize::new(BUTTON_SIZE, BUTTON_SIZE),
        ),
    );
    more.setBordered(false);
    more.setTitle(ns_string!("⋯"));
    if NSImage::class()
        .metaclass()
        .responds_to(sel!(imageWithSystemSymbolName:accessibilityDescription:))
        && let Some(icon) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            ns_string!("ellipsis"),
            Some(&label),
        )
    {
        more.setImage(Some(&icon));
        more.setImagePosition(NSCellImagePosition::ImageOnly);
    }
    more.setToolTip(Some(&label));
    more.setAutoresizingMask(
        Resize::ViewMinXMargin | Resize::ViewMinYMargin | Resize::ViewMaxYMargin,
    );

    let indicator = NSView::initWithFrame(
        NSView::alloc(mtm),
        centered(width, height, NSSize::new(INDICATOR_WIDTH, 16.0)),
    );
    indicator.setWantsLayer(true);
    indicator.setHidden(true);
    let center = Resize::ViewMinXMargin
        | Resize::ViewMaxXMargin
        | Resize::ViewMinYMargin
        | Resize::ViewMaxYMargin;
    indicator.setAutoresizingMask(center);
    let dots = std::array::from_fn(|index| {
        let dot = CALayer::layer();
        dot.setFrame(NSRect::new(
            NSPoint::new(6.0 + index as f64 * 9.0, 5.5),
            NSSize::new(5.0, 5.0),
        ));
        dot.setBackgroundColor(Some(&NSColor::labelColor().CGColor()));
        dot.setCornerRadius(2.5);
        if let Some(layer) = indicator.layer() {
            layer.addSublayer(&dot);
        }
        dot
    });

    let error = NSTextField::labelWithString(&NSString::from_str(labels.load_failed), mtm);
    error.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    error.setAlignment(NSTextAlignment::Center);
    error.setFrame(centered(
        width,
        height,
        NSSize::new((width - 80.0).max(0.0), 16.0),
    ));
    error.setAutoresizingMask(
        Resize::ViewWidthSizable | Resize::ViewMinYMargin | Resize::ViewMaxYMargin,
    );
    error.setHidden(true);

    let page = unsafe { Retained::retain(ptr::from_ref(page).cast_mut()).unwrap() };
    let bar = Titlebar::alloc(mtm).set_ivars(TitlebarState {
        page,
        more,
        indicator,
        dots,
        error,
        sidebar: CALayer::layer(),
        overlay,
        popup,
        split: Cell::new(0.0),
        inset: Cell::new(-1.0),
        failed: Cell::new(false),
    });
    let bar: Retained<Titlebar> = unsafe { msg_send![super(bar), initWithFrame: frame] };
    let state = bar.ivars();
    if overlay {
        bar.setWantsLayer(true);
        if let Some(layer) = bar.layer() {
            layer.setBackgroundColor(Some(&NSColor::windowBackgroundColor().CGColor()));
            layer.addSublayer(&state.sidebar);
        }
        bar.setAutoresizingMask(Resize::ViewWidthSizable | Resize::ViewMinYMargin);
        content.addSubview(&bar);
    } else {
        let accessory = NSTitlebarAccessoryViewController::new(mtm);
        accessory.setLayoutAttribute(NSLayoutAttribute::Right);
        accessory.setView(&bar);
        window.addTitlebarAccessoryViewController(&accessory);
    }
    bar.addSubview(&state.indicator);
    bar.addSubview(&state.error);
    bar.addSubview(&state.more);
    unsafe {
        let _: () = msg_send![&state.indicator, setAccessibilityElement: true];
        let _: () =
            msg_send![&state.indicator, setAccessibilityRole: ns_string!("AXProgressIndicator")];
        let _: () = msg_send![&state.indicator, setAccessibilityLabel: &*NSString::from_str(labels.loading)];
        let _: () = msg_send![&state.more, setAccessibilityLabel: &*label];
        state.more.setTarget(Some(&bar));
        state.more.setAction(Some(sel!(showPageMenu:)));
        for key in [ns_string!("URL"), ns_string!("loading")] {
            state.page.addObserver_forKeyPath_options_context(
                &bar,
                key,
                NSKeyValueObservingOptions::empty(),
                ptr::null_mut(),
            );
        }
    }
    bar.refresh();
}
