//! The GPUI side: one window that shows a native splash or error screen and hosts the
//! webview on top of it.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    App, Bounds, Context, FontWeight, Image, ImageFormat, IntoElement, ParentElement, Pixels,
    Render, SharedString, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowOptions, canvas, div, img, prelude::*, px, rgb, size,
};

use crate::config::APP_NAME;
use crate::webview::{self, Event, PhysicalBounds};

const ICON_PNG: &[u8] = include_bytes!("../../src-tauri/icons/128x128.png");

// RisuAI's default dark theme
const BG: u32 = 0x282a36;
const TEXT: u32 = 0xf8f8f2;
const MUTED: u32 = 0x94a3b8;
const ACCENT: u32 = 0x6272a4;
const ERROR: u32 = 0xff5555;

/// Show the webview after this long even if it never reports that the page loaded.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);

/// What the window should show.
pub enum Launch {
    /// Load the web UI from the local backend.
    App {
        url: String,
        webview_dir: PathBuf,
        devtools: bool,
    },
    /// Explain why the app cannot start.
    Error { title: String, details: Vec<String> },
}

pub fn run(launch: Launch) {
    platform_application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let options = window_options(cx);
            let open = cx.open_window(options, move |window, cx| {
                cx.new(|cx| RisuWindow::new(launch, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = open.await {
                    log::error!("Could not open the window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

#[cfg(target_os = "linux")]
fn platform_application() -> gpui::Application {
    // wry can only embed its webview into an X11 window
    gpui_platform::linux(gpui::WindowingModes::X11)
}

#[cfg(not(target_os = "linux"))]
fn platform_application() -> gpui::Application {
    gpui_platform::application()
}

fn window_options(cx: &mut App) -> WindowOptions {
    let icon = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map(|image| Arc::new(image.to_rgba8()))
        .map_err(|error| log::warn!("Could not decode the window icon: {error}"))
        .ok();
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.), px(820.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(360.), px(480.))),
        app_id: Some("co.aiclient.risu.gpui".into()),
        icon,
        ..Default::default()
    }
}

enum Status {
    Loading,
    Ready,
    Failed {
        title: SharedString,
        details: Vec<SharedString>,
    },
}

/// The webview, shared with the canvas that keeps its bounds in step with the window.
#[derive(Default)]
struct Slot {
    embedded: RefCell<Option<webview::Embedded>>,
    bounds: Cell<Option<PhysicalBounds>>,
}

impl Slot {
    fn with<R>(&self, f: impl FnOnce(&wry::WebView) -> R) -> Option<R> {
        self.embedded
            .borrow()
            .as_ref()
            .map(|embedded| f(&embedded.webview))
    }

    fn sync_bounds(&self, bounds: PhysicalBounds) {
        if self.bounds.get() == Some(bounds) {
            return;
        }
        if let Some(Err(error)) = self.with(|webview| webview.set_bounds(bounds.into())) {
            log::warn!("Could not resize the webview: {error}");
            return;
        }
        self.bounds.set(Some(bounds));
    }
}

pub struct RisuWindow {
    status: Status,
    slot: Rc<Slot>,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl RisuWindow {
    fn new(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            status: Status::Loading,
            slot: Rc::new(Slot::default()),
            _tasks: Vec::new(),
            _subscriptions: Vec::new(),
        };
        match launch {
            Launch::Error { title, details } => {
                this.status = Status::Failed {
                    title: title.into(),
                    details: details.into_iter().map(Into::into).collect(),
                };
            }
            Launch::App {
                url,
                webview_dir,
                devtools,
            } => {
                if let Err(error) = this.embed(&url, &webview_dir, devtools, window, cx) {
                    log::error!("{error:#}");
                    this.status = Status::Failed {
                        title: "The webview could not be started".into(),
                        details: format!("{error:#}")
                            .lines()
                            .map(|l| l.to_string().into())
                            .collect(),
                    };
                }
            }
        }
        this
    }

    fn embed(
        &mut self,
        url: &str,
        webview_dir: &std::path::Path,
        devtools: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        // GTK has to run for WebKitGTK to do anything, including loading the page
        #[cfg(target_os = "linux")]
        self._tasks.push(cx.spawn(async move |_, cx| {
            loop {
                webview::linux::pump_gtk();
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
            }
        }));

        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        let viewport = window.viewport_size();
        let bounds = physical_bounds(
            Bounds::new(gpui::point(px(0.), px(0.)), viewport),
            window.scale_factor(),
        );
        let embedded = webview::create(
            window,
            webview::Options {
                url,
                data_dir: webview_dir,
                devtools,
                bounds,
            },
            sender,
        )?;
        *self.slot.embedded.borrow_mut() = Some(embedded);
        self.slot.bounds.set(Some(bounds));

        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = receiver.next().await {
                let handled =
                    this.update_in(cx, |this, window, cx| this.on_event(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        }));
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(LOAD_TIMEOUT).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if matches!(this.status, Status::Loading) {
                    log::warn!("The page did not report that it loaded; showing it anyway");
                    this.reveal(window, cx);
                }
            });
        }));
        // The system focuses GPUI's window each time it is activated; pass that on to
        // the webview, which is a child window GPUI knows nothing about.
        self._subscriptions
            .push(cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() && matches!(this.status, Status::Ready) {
                    this.focus_webview(window);
                }
            }));
        Ok(())
    }

    fn on_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Loaded => {
                if matches!(self.status, Status::Loading) {
                    self.reveal(window, cx);
                }
            }
            Event::TitleChanged(title) => {
                let title = title.trim();
                window.set_window_title(if title.is_empty() { APP_NAME } else { title });
            }
            Event::DownloadFinished { path, success } => {
                let message = match (success, path) {
                    (true, Some(path)) => format!("Saved to {}", path.display()),
                    (true, None) => "Download finished".to_string(),
                    (false, _) => "Download failed".to_string(),
                };
                log::info!("{message}");
                self.slot.with(|webview| {
                    if let Err(error) = webview.evaluate_script(&webview::toast_script(&message)) {
                        log::warn!("Could not show the download message: {error}");
                    }
                });
            }
        }
    }

    fn reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status = Status::Ready;
        self.slot.with(|webview| {
            if let Err(error) = webview.set_visible(true) {
                log::error!("Could not show the webview: {error}");
            }
        });
        self.focus_webview(window);
        cx.notify();
    }

    fn focus_webview(&self, window: &Window) {
        self.slot.with(|webview| {
            if let Err(error) = webview.focus() {
                log::warn!("Could not focus the webview: {error}");
            }
            // On X11 that only moves GTK's focus; X itself sends keys to the window
            // the window manager focused, which is GPUI's, unless told otherwise
            #[cfg(target_os = "linux")]
            if window.is_window_active() {
                webview::linux::take_keyboard_focus(webview);
            }
        });
        #[cfg(not(target_os = "linux"))]
        let _ = window;
    }
}

fn physical_bounds(bounds: Bounds<Pixels>, scale: f32) -> PhysicalBounds {
    let x = (f32::from(bounds.origin.x) * scale).round();
    let y = (f32::from(bounds.origin.y) * scale).round();
    let width = (f32::from(bounds.size.width) * scale).round().max(1.);
    let height = (f32::from(bounds.size.height) * scale).round().max(1.);
    PhysicalBounds {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    }
}

impl Render for RisuWindow {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let slot = self.slot.clone();
        // Follows the window's size and keeps the webview covering it
        let tracker = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                slot.sync_bounds(physical_bounds(bounds, window.scale_factor()))
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let icon = img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            ICON_PNG.to_vec(),
        )))
        .size(px(96.))
        .rounded(px(20.));

        let content = match &self.status {
            Status::Ready => div(),
            Status::Loading => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .child(icon)
                .child(
                    div()
                        .text_size(px(28.))
                        .font_weight(FontWeight::BOLD)
                        .child(APP_NAME),
                )
                .child(div().text_color(rgb(MUTED)).child("Loading…")),
            Status::Failed { title, details } => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .max_w(px(720.))
                .px_8()
                .child(icon)
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ERROR))
                        .child(title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_4()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(ACCENT))
                        .text_color(rgb(MUTED))
                        .children(details.iter().cloned().map(|line| div().child(line))),
                ),
        };

        div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(15.))
            .child(content)
            .child(tracker)
    }
}
