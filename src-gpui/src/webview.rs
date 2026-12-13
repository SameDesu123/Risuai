//! The OS webview that draws the web UI, embedded as a child of the GPUI window.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use futures::channel::mpsc::UnboundedSender;
use raw_window_handle::HasWindowHandle;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

/// What the webview reports back to the window.
pub enum Event {
    /// The page finished loading, so the webview can replace the splash screen.
    Loaded,
    TitleChanged(String),
    DownloadFinished {
        path: Option<PathBuf>,
        success: bool,
    },
    /// A message the page posted with `window.ipc.postMessage`, for the native UI.
    Ipc(String),
}

pub struct Options<'a> {
    pub url: &'a str,
    /// Where the webview keeps cookies, caches, localStorage and IndexedDB.
    pub data_dir: &'a Path,
    pub devtools: bool,
    pub bounds: PhysicalBounds,
    /// Given to the main frame only. The page has to send it back with every IPC
    /// message, so the native UI only listens to the app itself.
    pub ipc_token: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<PhysicalBounds> for Rect {
    fn from(bounds: PhysicalBounds) -> Self {
        Rect {
            position: PhysicalPosition::new(bounds.x, bounds.y).into(),
            // A zero-sized X11 window is an error
            size: PhysicalSize::new(bounds.width.max(1), bounds.height.max(1)).into(),
        }
    }
}

/// The webview and the context it was created with, which has to outlive it.
pub struct Embedded {
    pub webview: WebView,
    _context: WebContext,
}

/// Sent to links the page opens in a new window, and to plain links that leave the
/// app: they go to the user's browser instead of replacing the app.
const EXTERNAL_LINKS_SCRIPT: &str = r#"
document.addEventListener('click', (event) => {
    if (event.defaultPrevented || event.button !== 0) return;
    const anchor = event.target instanceof Element ? event.target.closest('a[href]') : null;
    if (!anchor || anchor.hasAttribute('download')) return;
    let url;
    try { url = new URL(anchor.href, location.href); } catch { return; }
    if (url.origin === location.origin) return;
    if (!['http:', 'https:', 'mailto:'].includes(url.protocol)) return;
    event.preventDefault();
    window.open(url.href, '_blank');
});
"#;

/// Tells the page it can talk to the native UI, before any of its scripts run.
fn ipc_token_script(token: &str) -> String {
    let token = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".into());
    format!("window.__RISU_GPUI_IPC__ = {token};")
}

/// Runs a native UI command in the page.
pub fn command_script(command_json: &str) -> String {
    format!("window.__risuGpui && window.__risuGpui.handle({command_json});")
}

pub fn create(
    parent: &impl HasWindowHandle,
    options: Options<'_>,
    events: UnboundedSender<Event>,
) -> Result<Embedded> {
    let mut context = WebContext::new(Some(options.data_dir.to_path_buf()));

    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(options.url)
        .with_bounds(options.bounds.into())
        // Shown once the page has loaded, so the splash is visible until then
        .with_visible(false)
        .with_focused(true)
        .with_devtools(options.devtools)
        .with_clipboard(true)
        .with_background_color((0x28, 0x2a, 0x36, 0xff))
        .with_initialization_script_for_main_only(EXTERNAL_LINKS_SCRIPT, true)
        .with_initialization_script_for_main_only(ipc_token_script(options.ipc_token), true)
        .with_ipc_handler({
            let events = events.clone();
            move |request| {
                let _ = events.unbounded_send(Event::Ipc(request.into_body()));
            }
        })
        .with_on_page_load_handler({
            let events = events.clone();
            move |event, _url| {
                if let PageLoadEvent::Finished = event {
                    let _ = events.unbounded_send(Event::Loaded);
                }
            }
        })
        .with_document_title_changed_handler({
            let events = events.clone();
            move |title| {
                let _ = events.unbounded_send(Event::TitleChanged(title));
            }
        })
        .with_new_window_req_handler(|url, _features| {
            open_externally(&url);
            NewWindowResponse::Deny
        })
        // Exports are saved to the Downloads folder, without overwriting anything
        .with_download_started_handler(|_url, _destination| true)
        .with_download_completed_handler(move |_url, path, success| {
            let _ = events.unbounded_send(Event::DownloadFinished { path, success });
        });

    #[cfg(target_os = "linux")]
    let webview = builder.build_as_child(&linux::XlibParent::of(parent)?);
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build_as_child(parent);

    let webview = webview.context("Could not create the webview")?;
    Ok(Embedded {
        webview,
        _context: context,
    })
}

fn open_externally(url: &str) {
    let allowed = url::Url::parse(url)
        .map(|url| matches!(url.scheme(), "http" | "https" | "mailto"))
        .unwrap_or(false);
    if !allowed {
        log::warn!("Not opening {url:?}: only web and mail links are opened outside the app");
        return;
    }
    if let Err(error) = open::that_detached(url) {
        log::error!("Could not open {url}: {error}");
    }
}

/// A short message in the corner of the page, used to say where a download went.
pub fn toast_script(message: &str) -> String {
    let message = serde_json::to_string(message).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(() => {{
    const toast = document.createElement('div');
    toast.textContent = {message};
    toast.setAttribute('role', 'status');
    Object.assign(toast.style, {{
        position: 'fixed', right: '16px', bottom: '16px', zIndex: '2147483647',
        maxWidth: 'min(480px, calc(100vw - 32px))', padding: '10px 14px',
        borderRadius: '8px', background: '#21222c', color: '#f8f8f2',
        border: '1px solid #6272a4', boxShadow: '0 4px 16px rgba(0,0,0,.4)',
        font: '14px system-ui, sans-serif', wordBreak: 'break-all',
        transition: 'opacity .3s', opacity: '1', pointerEvents: 'none',
    }});
    document.body.appendChild(toast);
    setTimeout(() => {{ toast.style.opacity = '0'; }}, 4000);
    setTimeout(() => toast.remove(), 4500);
}})();"#
    )
}

#[cfg(target_os = "linux")]
pub mod linux {
    use std::ffi::{c_int, c_ulong};
    use std::num::NonZeroU32;

    use anyhow::{Result, bail};
    use raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XlibWindowHandle,
    };

    /// GPUI describes its X11 windows with an XCB handle, while wry's WebKitGTK backend
    /// only takes an Xlib one. Both name the same X window by the same id.
    pub struct XlibParent(c_ulong);

    impl XlibParent {
        pub fn of(window: &impl HasWindowHandle) -> Result<Self> {
            let handle = window
                .window_handle()
                .map_err(|e| anyhow::anyhow!("The window has no handle: {e}"))?;
            match handle.as_raw() {
                RawWindowHandle::Xcb(xcb) => Ok(Self(NonZeroU32::get(xcb.window) as c_ulong)),
                RawWindowHandle::Xlib(xlib) => Ok(Self(xlib.window)),
                other => bail!(
                    "The webview can only be embedded in an X11 window, but the window is {other:?}. \
                     On Wayland, run under XWayland."
                ),
            }
        }
    }

    impl HasWindowHandle for XlibParent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let raw = RawWindowHandle::Xlib(XlibWindowHandle::new(self.0));
            // SAFETY: the X window outlives the webview, which is dropped with the
            // GPUI view that lives inside that window.
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    /// Runs pending GTK work. wry's WebKitGTK backend needs GTK's main loop, which
    /// GPUI does not run, so the window calls this on a short timer.
    pub fn pump_gtk() {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
    }

    /// Moves X keyboard focus into the webview's child window.
    ///
    /// Window managers focus the top-level window, which is GPUI's. X then only
    /// sends keys to the webview while the pointer is over it, so typing stops
    /// as soon as the pointer leaves the window. Call this while the window is
    /// active and the webview is shown.
    pub fn take_keyboard_focus(webview: &wry::WebView) {
        let Some((display, xid)) = view_window(webview) else {
            return;
        };
        log::debug!("Giving keyboard focus to the webview's X window {xid:#x}");
        set_input_focus(&display, xid);
    }

    /// Whether X sends keys to the webview, as it does from `take_keyboard_focus`
    /// until another window takes them.
    ///
    /// GPUI counts its window as inactive meanwhile, even though the webview inside
    /// it has the keys.
    pub fn has_keyboard_focus(webview: &wry::WebView) -> bool {
        let Some((display, xid)) = view_window(webview) else {
            return false;
        };
        let mut focus: c_ulong = 0;
        let mut revert_to: c_int = 0;
        // SAFETY: the display is GDK's open connection, and both pointers are valid
        // for the call
        unsafe {
            x11::xlib::XGetInputFocus(display.xdisplay(), &mut focus, &mut revert_to);
        }
        focus == xid
    }

    /// The view's own X window: GDK listens for keys there. It does not on the
    /// window wry wraps the view in, so keys sent there would reach GPUI instead.
    fn view_window(webview: &wry::WebView) -> Option<(gdkx11::X11Display, c_ulong)> {
        use gtk::prelude::*;
        use wry::WebViewExtUnix;

        let view_window = webview.webview().window()?;
        let display = view_window
            .display()
            .downcast::<gdkx11::X11Display>()
            .ok()?;
        let view_window = view_window.downcast::<gdkx11::X11Window>().ok()?;
        Some((display, view_window.xid()))
    }

    /// Gives X keyboard focus back to GPUI's own window, for the native UI.
    ///
    /// The webview keeps the focus it was given while it is moved out of sight,
    /// so without this, keys would still go to the hidden page.
    pub fn take_keyboard_focus_for(window: &XlibParent) {
        use gtk::prelude::*;

        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let Ok(display) = display.downcast::<gdkx11::X11Display>() else {
            return;
        };
        log::debug!("Giving keyboard focus to GPUI's X window {:#x}", window.0);
        set_input_focus(&display, window.0);
    }

    fn set_input_focus(display: &gdkx11::X11Display, xid: c_ulong) {
        // A window that is not mapped yet makes X answer BadMatch; that is harmless
        // here, but GDK aborts on X errors that are not trapped.
        display.error_trap_push();
        // SAFETY: the display is GDK's open connection and the window id is live
        unsafe {
            x11::xlib::XSetInputFocus(
                display.xdisplay(),
                xid,
                x11::xlib::RevertToParent,
                x11::xlib::CurrentTime,
            );
        }
        display.error_trap_pop_ignored();
    }
}
