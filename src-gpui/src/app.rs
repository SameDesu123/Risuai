//! The GPUI side: one window that shows a native splash or error screen, the native
//! chat screen, and the webview that runs Risuai.
//!
//! The webview always runs the app. While the native chat screen is showing, the
//! webview is moved out of the window rather than hidden, so the page keeps running
//! at full speed: it streams replies and reports them over the bridge.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    App, Bounds, ClickEvent, Context, Entity, FontWeight, Image, ImageFormat, IntoElement,
    ParentElement, Pixels, Render, SharedString, Styled, Subscription, Task, TitlebarOptions,
    Window, WindowBounds, WindowOptions, canvas, div, img, point, prelude::*, px, rgb, size,
};

use crate::bridge::{self, Blocked, Command, Incoming};
use crate::config::{APP_NAME, Config, State};
use crate::native::text_area;
use crate::native::theme::Fonts;
use crate::native::{ChatScreen, tab_button, text_button};
use crate::webview::{self, Event, PhysicalBounds};

const ICON_PNG: &[u8] = include_bytes!("../../src-tauri/icons/128x128.png");

// Risuai's default dark theme
const BG: u32 = 0x282a36;
const TEXT: u32 = 0xf8f8f2;
const MUTED: u32 = 0x94a3b8;
const ACCENT: u32 = 0x6272a4;
const ERROR: u32 = 0xff5555;

/// Show the webview after this long even if it never reports that the page loaded.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the splash waits for the page's bridge before showing the web UI, which
/// is what a build of the web UI without the native screen needs.
const BRIDGE_TIMEOUT: Duration = Duration::from_secs(3);
const BAR_HEIGHT: f32 = 40.;
/// How far right of the window the webview goes while the native screen shows.
const AWAY: f32 = 64.;

/// What the window should show.
pub enum Launch {
    /// Load the web UI from the local backend.
    App {
        url: String,
        config: Config,
        state: State,
    },
    /// Explain why the app cannot start.
    Error { title: String, details: Vec<String> },
}

pub fn run(launch: Launch) {
    platform_application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            text_area::bind_keys(cx);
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

/// What fills the window below the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    /// The splash screen, while the page starts.
    Splash,
    /// The web UI.
    Web,
    /// The native chat screen, with the webview out of sight.
    Native,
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

    fn run(&self, command: &Command) {
        if let Some(Err(error)) = self.with(|webview| webview.evaluate_script(&command.script())) {
            log::warn!("Could not send {command:?} to the page: {error}");
        }
    }
}

/// What the window remembers between launches.
struct Saved {
    config: Config,
    state: State,
}

pub struct RisuWindow {
    status: Status,
    layout: Layout,
    slot: Rc<Slot>,
    screen: Option<Entity<ChatScreen>>,
    /// Only the app's own page knows it; messages without it are dropped.
    ipc_token: String,
    /// Whether the page's bridge has said hello since it last loaded.
    hello: bool,
    /// Why the page says the native screen cannot be used, if it does.
    app_blocked: Option<Blocked>,
    /// A dialog only the web UI can show is open.
    web_alert: bool,
    /// The user's choice of the native screen over the web UI.
    prefer_native: bool,
    /// The splash may still wait for the page to be ready for the native screen.
    may_hold: bool,
    saved: Option<Saved>,
    /// An installed font for the splash and error screens.
    font: SharedString,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl RisuWindow {
    fn new(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            status: Status::Loading,
            layout: Layout::Splash,
            slot: Rc::new(Slot::default()),
            screen: None,
            ipc_token: String::new(),
            hello: false,
            app_blocked: Some(Blocked::Loading),
            web_alert: false,
            prefer_native: true,
            may_hold: true,
            saved: None,
            font: Fonts::detect(cx).ui,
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
            Launch::App { url, config, state } => {
                this.prefer_native = state.native_ui.unwrap_or(true);
                let result = this.embed(&url, &config, window, cx);
                this.saved = Some(Saved { config, state });
                if let Err(error) = result {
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
        config: &Config,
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

        let screen = cx.new(|cx| ChatScreen::new(config.save_dir.clone(), window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &screen,
            window,
            |this, _, command: &Command, _, _| this.slot.run(command),
        ));
        self.screen = Some(screen);
        self.ipc_token = crate::server::random_token();

        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        let viewport = window.viewport_size();
        let bounds = physical_bounds(
            Bounds::new(point(px(0.), px(0.)), viewport),
            window.scale_factor(),
        );
        let embedded = webview::create(
            window,
            webview::Options {
                url,
                data_dir: &config.webview_dir,
                devtools: config.devtools,
                bounds,
                ipc_token: &self.ipc_token,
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
        if std::env::var_os("RISU_GPUI_DIAG").is_some() {
            // Shows in the log whether the page keeps running while out of sight
            let slot = self.slot.clone();
            self._tasks.push(cx.spawn(async move |_, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    slot.run(&Command::Diag);
                }
            }));
        }
        // The system focuses GPUI's window each time it is activated; pass that on to
        // whichever of the two screens is showing.
        self._subscriptions
            .push(cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.focus_current(window, cx);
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
                if self.layout == Layout::Native {
                    if let Some(screen) = &self.screen {
                        screen.update(cx, |screen, cx| screen.show_toast(message, cx));
                    }
                } else {
                    self.slot.with(|webview| {
                        if let Err(error) =
                            webview.evaluate_script(&webview::toast_script(&message))
                        {
                            log::warn!("Could not show the download message: {error}");
                        }
                    });
                }
            }
            Event::Ipc(message) => {
                if let Some(incoming) = bridge::parse(&message, &self.ipc_token) {
                    self.on_bridge(incoming, window, cx);
                }
            }
        }
    }

    fn on_bridge(&mut self, incoming: Incoming, window: &mut Window, cx: &mut Context<Self>) {
        let Some(screen) = self.screen.clone() else {
            return;
        };
        match incoming {
            Incoming::Hello => {
                // The page (re)started: it knows nothing of the native screen yet
                log::info!("The page's native UI bridge is up");
                self.hello = true;
                self.app_blocked = Some(Blocked::Loading);
                self.web_alert = false;
                if self.layout == Layout::Native {
                    self.layout = Layout::Web;
                }
                self.slot.run(&Command::Hello);
            }
            Incoming::App(app) => {
                self.app_blocked = app.blocked();
                screen.update(cx, |screen, cx| screen.apply_app(*app, cx));
            }
            Incoming::Chat(update) => {
                screen.update(cx, |screen, cx| screen.apply_chat(*update, cx));
                return;
            }
            Incoming::Alert(alert) => {
                self.web_alert = alert.kind == "web";
                screen.update(cx, |screen, cx| screen.apply_alert(*alert, window, cx));
                if self.layout == Layout::Native {
                    self.focus_current(window, cx);
                }
            }
            Incoming::Diag {
                frames,
                ticks,
                visibility,
            } => {
                log::info!(
                    "Page activity in the last second ({:?}): {frames} frames, {ticks} timer ticks, {visibility}",
                    self.layout
                );
                return;
            }
        }
        self.refresh(window, cx);
        cx.notify();
    }

    fn reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status = Status::Ready;
        self.slot.with(|webview| {
            if let Err(error) = webview.set_visible(true) {
                log::error!("Could not show the webview: {error}");
            }
        });
        // Wait a little for the native screen rather than flashing the web UI first
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(BRIDGE_TIMEOUT).await;
            let waiting = this
                .update_in(cx, |this, window, cx| {
                    if this.hello {
                        return true;
                    }
                    log::warn!("The page has no native UI bridge; showing the web UI");
                    this.stop_holding(window, cx);
                    false
                })
                .unwrap_or(false);
            if waiting {
                cx.background_executor()
                    .timer(LOAD_TIMEOUT.saturating_sub(BRIDGE_TIMEOUT))
                    .await;
                let _ = this.update_in(cx, |this, window, cx| this.stop_holding(window, cx));
            }
        }));
        self.refresh(window, cx);
        cx.notify();
    }

    fn stop_holding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.may_hold = false;
        self.refresh(window, cx);
        cx.notify();
    }

    /// Why the native screen cannot be shown right now, if it cannot.
    fn blocked(&self) -> Option<Blocked> {
        if !self.hello {
            Some(Blocked::NoBridge)
        } else if self.web_alert {
            Some(Blocked::WebDialog)
        } else {
            self.app_blocked
        }
    }

    fn wanted_layout(&self) -> Layout {
        if !matches!(self.status, Status::Ready) {
            return Layout::Splash;
        }
        let blocked = self.blocked();
        if self.prefer_native && self.screen.is_some() {
            match blocked {
                None => return Layout::Native,
                Some(Blocked::NoBridge | Blocked::Loading) if self.may_hold => {
                    return Layout::Splash;
                }
                Some(_) => {}
            }
        }
        Layout::Web
    }

    /// Switches to the screen the current state calls for.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.wanted_layout();
        if layout == self.layout {
            return;
        }
        log::debug!("Showing {layout:?} instead of {:?}", self.layout);
        let was_native = self.layout == Layout::Native;
        self.layout = layout;
        let native = layout == Layout::Native;
        if native != was_native {
            self.slot.run(&Command::Mode { native });
        }
        self.focus_current(window, cx);
        cx.notify();
    }

    fn set_prefer_native(&mut self, prefer: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.prefer_native == prefer {
            return;
        }
        self.prefer_native = prefer;
        if let Some(saved) = &mut self.saved {
            saved.state.native_ui = Some(prefer);
            saved.config.save_state(&saved.state);
        }
        self.refresh(window, cx);
        cx.notify();
    }

    /// Gives the keyboard to the screen that is showing.
    fn focus_current(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.layout {
            Layout::Splash => {}
            Layout::Web => self.focus_webview(window),
            Layout::Native => {
                self.unfocus_webview(window);
                if let Some(screen) = &self.screen {
                    screen.update(cx, |screen, cx| screen.focus_input(window, cx));
                }
            }
        }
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

    /// Takes the keyboard back from the webview, which keeps it while out of sight.
    fn unfocus_webview(&self, window: &Window) {
        // A click in the page that closes the last thing keeping the web UI up
        // leaves the keys with the webview, and GPUI's window inactive
        #[cfg(target_os = "linux")]
        if window.is_window_active()
            || self.slot.with(webview::linux::has_keyboard_focus) == Some(true)
        {
            match webview::linux::XlibParent::of(window) {
                Ok(parent) => webview::linux::take_keyboard_focus_for(&parent),
                Err(error) => log::warn!("Could not focus the window: {error:#}"),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = window;
            self.slot.with(|webview| {
                if let Err(error) = webview.focus_parent() {
                    log::warn!("Could not take the focus from the webview: {error}");
                }
            });
        }
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let screen = self.screen.as_ref()?.read(cx);
        let theme = screen.theme().clone();
        let strings = screen.strings();
        let native = self.layout == Layout::Native;
        let title = native
            .then(|| screen.title())
            .flatten()
            .unwrap_or_else(|| APP_NAME.into());
        // Says why the native screen the user asked for is not showing
        let reason = self
            .prefer_native
            .then(|| self.blocked())
            .flatten()
            .filter(|_| !native)
            .map(|blocked| strings.blocked(blocked));

        let menu = native.then(|| {
            let line = |_| div().w(px(14.)).h(px(2.)).rounded(px(1.)).bg(theme.text2);
            let hover = theme.selected;
            div()
                .id("toggle-sidebar")
                .flex_none()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(3.))
                .p_2()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .children((0..3).map(line))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(screen) = &this.screen {
                        screen.update(cx, |screen, cx| screen.toggle_sidebar(cx));
                    }
                }))
        });

        let switch = div()
            .flex_none()
            .flex()
            .w(px(150.))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(theme.darkbg)
            .border_1()
            .border_color(theme.darkborder)
            .child(
                tab_button("use-native", strings.native(), self.prefer_native, &theme).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.set_prefer_native(true, window, cx)
                    }),
                ),
            )
            .child(
                tab_button("use-web", strings.web(), !self.prefer_native, &theme).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.set_prefer_native(false, window, cx)
                    }),
                ),
            );

        let settings = self.hello.then(|| {
            text_button("open-settings", strings.settings(), &theme)
                .text_size(px(13.))
                .py(px(4.))
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, _| this.slot.run(&Command::OpenSettings)),
                )
        });

        Some(
            div()
                .flex_none()
                .h(px(BAR_HEIGHT))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .bg(theme.darkbg)
                .border_b_1()
                .border_color(theme.darkborder)
                .text_color(theme.text)
                .font_family(theme.fonts.ui.clone())
                .text_size(px(14.))
                .children(menu)
                .child(
                    div()
                        .flex_none()
                        .max_w(px(320.))
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme.text2)
                        .children(reason),
                )
                .child(switch)
                .children(settings),
        )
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

/// Keeps the webview over `bounds`, or the same size just right of the window when
/// it should not be seen. Moving it rather than hiding it keeps the page running.
fn tracker(slot: Rc<Slot>, on_screen: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |mut bounds, _, window, _| {
            if !on_screen {
                bounds.origin.x = window.viewport_size().width + px(AWAY);
            }
            slot.sync_bounds(physical_bounds(bounds, window.scale_factor()))
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl Render for RisuWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Status::Ready = self.status
            && self.layout != Layout::Splash
        {
            let native = self.layout == Layout::Native;
            let bar = self.render_bar(cx);
            let content = div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .when_some(self.screen.clone().filter(|_| native), |content, screen| {
                    content.child(screen)
                })
                .child(tracker(self.slot.clone(), !native));
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(BG))
                .children(bar)
                .child(content)
                .into_any_element();
        }

        let icon = img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            ICON_PNG.to_vec(),
        )))
        .size(px(96.))
        .rounded(px(20.));

        let content = match &self.status {
            Status::Loading | Status::Ready => div()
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
            .font_family(self.font.clone())
            .text_size(px(15.))
            .child(content)
            .child(tracker(self.slot.clone(), false))
            .into_any_element()
    }
}
