//! The native chat screen, drawn by GPUI from what the page reports over the bridge.
//!
//! The page stays in charge of the data and of generating replies: this screen shows
//! the open chat and the character list, and sends the user's actions back as
//! [`Command`]s, which the window passes on to the page.

pub mod avatars;
mod blocks;
mod render;
pub mod strings;
pub mod text_area;
pub mod theme;

pub(crate) use render::{tab_button, text_button};

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FollowMode, ListAlignment, ListState, RenderImage, SharedString, Subscription, Window, px,
};

use crate::bridge::{AlertState, AppState, ChatUpdate, Command};
use avatars::Avatars;
use blocks::{Message, Prepared};
use strings::Strings;
use text_area::{EnterMode, TextArea, TextAreaColors, TextAreaEvent};
use theme::{Fonts, Theme};

/// How long a toast stays up.
const TOAST_TIME: Duration = Duration::from_secs(3);
/// `toggled` key of the blocks of a markdown dialog.
const ALERT_KEY: i64 = -2;
/// `toggled` key of the greeting.
const FIRST_KEY: i64 = -1;

/// One entry of the message list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The button that shows older messages.
    More,
    /// The greeting.
    First,
    /// The message at this index of the chat.
    Message(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Characters,
    Chats,
}

struct Editing {
    index: usize,
    area: Entity<TextArea>,
    _subscription: Subscription,
}

struct Alert {
    state: AlertState,
    blocks: Vec<Prepared>,
    input: Option<(Entity<TextArea>, Subscription)>,
}

struct Toast {
    id: u64,
    text: SharedString,
}

pub struct ChatScreen {
    fonts: Fonts,
    theme: Theme,
    strings: Strings,
    app: AppState,
    avatars: Avatars,
    sidebar_open: bool,
    tab: Tab,
    chat_key: String,
    start: usize,
    total: usize,
    messages: BTreeMap<usize, Message>,
    first: Option<Message>,
    has_first: bool,
    streaming: bool,
    notice: Option<SharedString>,
    rows: Vec<Row>,
    list: ListState,
    /// `<details>` the user opened or closed, by message (see `Row` keys) and id.
    toggled: HashSet<(i64, u32)>,
    editing: Option<Editing>,
    input: Entity<TextArea>,
    alert: Option<Alert>,
    toasts: Vec<Toast>,
    next_toast: u64,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Command> for ChatScreen {}

impl Focusable for ChatScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ChatScreen {
    pub fn new(save_dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fonts = Fonts::detect(cx);
        let theme = Theme::default_dark(fonts.clone());
        let strings = Strings::default();
        let colors = area_colors(&theme);
        let placeholder = strings.placeholder();
        let input = cx.new(|cx| {
            let mut area = TextArea::new(placeholder, 1..8, colors, cx);
            area.set_enter_mode(EnterMode::Submit);
            area
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &TextAreaEvent, window, cx| {
                if *event == TextAreaEvent::Submit {
                    this.send(window, cx);
                }
            },
        );
        let list = ListState::new(0, ListAlignment::Top, px(1000.));
        list.set_follow_mode(FollowMode::Tail);
        Self {
            fonts,
            theme,
            strings,
            app: AppState::default(),
            avatars: Avatars::new(save_dir),
            sidebar_open: true,
            tab: Tab::Characters,
            chat_key: String::new(),
            start: 0,
            total: 0,
            messages: BTreeMap::new(),
            first: None,
            has_first: false,
            streaming: false,
            notice: None,
            rows: Vec::new(),
            list,
            toggled: HashSet::new(),
            editing: None,
            input,
            alert: None,
            toasts: Vec::new(),
            next_toast: 0,
            focus_handle: cx.focus_handle(),
            _subscriptions: vec![subscription],
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn strings(&self) -> &Strings {
        &self.strings
    }

    /// Name of the open character, if one is open.
    pub fn title(&self) -> Option<SharedString> {
        (self.app.selected >= 0 && !self.app.selected_name.is_empty())
            .then(|| self.app.selected_name.clone().into())
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    /// Puts the keyboard in the field the user most likely wants: an open dialog's,
    /// the message being edited, or the message box.
    pub fn focus_input(&self, window: &mut Window, cx: &mut App) {
        if let Some(alert) = &self.alert {
            match &alert.input {
                Some((area, _)) => area.focus_handle(cx).focus(window, cx),
                None => window.focus(&self.focus_handle, cx),
            }
        } else if let Some(editing) = &self.editing {
            editing.area.focus_handle(cx).focus(window, cx);
        } else {
            self.input.focus_handle(cx).focus(window, cx);
        }
    }

    pub fn apply_app(&mut self, app: AppState, cx: &mut Context<Self>) {
        if app.theme != self.app.theme {
            self.theme = Theme::new(&app.theme, self.fonts.clone());
            self.restyle(cx);
        }
        if app.lang != self.app.lang || app.strings != self.app.strings {
            self.strings = Strings::new(&app.lang, app.strings.clone());
            let placeholder = self.strings.placeholder();
            self.input
                .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        }
        let enter = if app.sends_with_enter() {
            EnterMode::Submit
        } else {
            EnterMode::ShiftSubmits
        };
        self.input
            .update(cx, |input, _| input.set_enter_mode(enter));
        if app.characters != self.app.characters
            || app.selected_avatar != self.app.selected_avatar
            || app.user_avatar != self.app.user_avatar
        {
            // A picture that failed may have been saved since
            self.avatars.retry_failed();
        }
        if app.chat_page != self.app.chat_page || app.selected != self.app.selected {
            self.tab_follow_selection();
        }
        self.app = app;
        cx.notify();
    }

    fn tab_follow_selection(&mut self) {
        // Nothing to pick from the chat list without a character
        if self.app.selected < 0 {
            self.tab = Tab::Characters;
        }
    }

    pub fn apply_chat(&mut self, update: ChatUpdate, cx: &mut Context<Self>) {
        let new_chat = update.key != self.chat_key;
        if new_chat {
            self.chat_key = update.key.clone();
            self.messages.clear();
            self.first = None;
            self.toggled.clear();
            self.editing = None;
        }
        if update.full {
            self.messages.clear();
        }
        let (start, total) = (update.start, update.total);
        self.start = start;
        self.total = total;
        self.messages.retain(|&i, _| i >= start && i < total);

        let mut changed = Vec::new();
        for view in update.items {
            let Ok(i) = usize::try_from(view.i) else {
                continue;
            };
            if i < start || i >= total {
                continue;
            }
            self.messages.insert(i, Message::new(view, &self.theme));
            changed.push(Row::Message(i));
        }
        if let Some(first) = update.first {
            self.first = Some(Message::new(first, &self.theme));
            changed.push(Row::First);
        }
        self.has_first = update.has_first;
        self.streaming = update.streaming;
        self.notice = update
            .notice
            .filter(|notice| !notice.is_empty())
            .map(Into::into);
        if let Some(editing) = &self.editing
            && !self.messages.contains_key(&editing.index)
        {
            self.editing = None;
        }

        let rows = self.compute_rows();
        if new_chat {
            self.list.reset(rows.len());
            self.list.set_follow_mode(FollowMode::Tail);
        } else {
            let (removed, count) = splice_range(&self.rows, &rows);
            if !removed.is_empty() || count > 0 {
                self.list.splice(removed.clone(), count);
            }
            let inserted = removed.start..removed.start + count;
            for row in changed {
                if let Some(ix) = rows.iter().position(|r| *r == row)
                    && !inserted.contains(&ix)
                {
                    self.list.remeasure_items(ix..ix + 1);
                }
            }
        }
        self.rows = rows;
        cx.notify();
    }

    fn compute_rows(&self) -> Vec<Row> {
        if self.notice.is_some() {
            return Vec::new();
        }
        let mut rows = Vec::with_capacity(self.messages.len() + 2);
        if self.start > 0 {
            rows.push(Row::More);
        }
        if self.has_first && self.first.is_some() {
            rows.push(Row::First);
        }
        rows.extend(self.messages.keys().map(|&i| Row::Message(i)));
        rows
    }

    pub fn apply_alert(&mut self, state: AlertState, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .alert
            .as_ref()
            .is_some_and(|alert| alert.state == state)
        {
            return;
        }
        match state.kind.as_str() {
            "none" | "web" => {
                let had_alert = self.alert.take().is_some();
                if had_alert && state.kind == "none" {
                    self.focus_input(window, cx);
                }
            }
            "toast" => {
                self.alert = None;
                self.show_toast(state.msg, cx);
            }
            kind => {
                let blocks = blocks::prepare(&state.blocks, &self.theme);
                let input = (kind == "input").then(|| {
                    let colors = area_colors(&self.theme);
                    let initial = state.def.clone();
                    let area = cx.new(|cx| {
                        let mut area = TextArea::new("", 1..6, colors, cx);
                        area.set_enter_mode(EnterMode::Submit);
                        area.set_text(&initial, cx);
                        area
                    });
                    let subscription = cx.subscribe_in(
                        &area,
                        window,
                        |this, area, event: &TextAreaEvent, window, cx| {
                            if *event == TextAreaEvent::Submit {
                                let text = area.read(cx).text().to_string();
                                this.reply_alert(text, window, cx);
                            }
                        },
                    );
                    (area, subscription)
                });
                self.alert = Some(Alert {
                    state,
                    blocks,
                    input,
                });
                self.toggled.retain(|(key, _)| *key != ALERT_KEY);
                self.focus_input(window, cx);
            }
        }
        cx.notify();
    }

    fn reply_alert(&mut self, msg: String, window: &mut Window, cx: &mut Context<Self>) {
        self.alert = None;
        cx.emit(Command::AlertReply { msg });
        self.focus_input(window, cx);
        cx.notify();
    }

    pub fn show_toast(&mut self, text: String, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast {
            id,
            text: text.into(),
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_TIME).await;
            let _ = this.update(cx, |this, cx| {
                this.toasts.retain(|toast| toast.id != id);
                cx.notify();
            });
        })
        .detach();
    }

    /// Prepares everything again for a new theme.
    fn restyle(&mut self, cx: &mut Context<Self>) {
        for message in self.messages.values_mut() {
            message.restyle(&self.theme);
        }
        if let Some(first) = &mut self.first {
            first.restyle(&self.theme);
        }
        if let Some(alert) = &mut self.alert {
            alert.blocks = blocks::prepare(&alert.state.blocks, &self.theme);
        }
        let colors = area_colors(&self.theme);
        let mut areas = vec![self.input.clone()];
        areas.extend(self.editing.as_ref().map(|editing| editing.area.clone()));
        areas.extend(
            self.alert
                .as_ref()
                .and_then(|alert| alert.input.as_ref())
                .map(|(area, _)| area.clone()),
        );
        for area in areas {
            area.update(cx, |area, cx| area.set_colors(colors, cx));
        }
        self.list.remeasure();
    }

    fn send(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.app.busy || self.app.selected < 0 {
            return;
        }
        let text = self.input.read(cx).text().to_string();
        self.input.update(cx, |input, cx| input.set_text("", cx));
        cx.emit(Command::Send { text });
    }

    fn copy_message(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let message = match index {
            Some(index) => self.messages.get(&index),
            None => self.first.as_ref(),
        };
        if let Some(message) = message {
            cx.write_to_clipboard(ClipboardItem::new_string(message.view.raw.clone()));
            let copied = self.strings.copied().to_string();
            self.show_toast(copied, cx);
        }
    }

    fn start_edit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.messages.get(&index) else {
            return;
        };
        let raw = message.view.raw.clone();
        let colors = area_colors(&self.theme);
        let area = cx.new(|cx| {
            let mut area = TextArea::new("", 3..16, colors, cx);
            area.set_text(&raw, cx);
            area
        });
        let subscription = cx.subscribe_in(
            &area,
            window,
            |this, _, event: &TextAreaEvent, window, cx| match event {
                TextAreaEvent::Submit => this.save_edit(window, cx),
                TextAreaEvent::Cancel => this.cancel_edit(window, cx),
            },
        );
        area.focus_handle(cx).focus(window, cx);
        let previous = self.editing.replace(Editing {
            index,
            area,
            _subscription: subscription,
        });
        if let Some(previous) = previous {
            self.remeasure(Row::Message(previous.index));
        }
        self.remeasure(Row::Message(index));
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let text = editing.area.read(cx).text().to_string();
        cx.emit(Command::Edit {
            index: editing.index,
            text,
        });
        self.remeasure(Row::Message(editing.index));
        self.focus_input(window, cx);
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = self.editing.take() {
            self.remeasure(Row::Message(editing.index));
        }
        self.focus_input(window, cx);
        cx.notify();
    }

    fn toggle_fold(&mut self, key: i64, id: u32, cx: &mut Context<Self>) {
        if !self.toggled.remove(&(key, id)) {
            self.toggled.insert((key, id));
        }
        match usize::try_from(key) {
            Ok(index) => self.remeasure(Row::Message(index)),
            Err(_) if key == FIRST_KEY => self.remeasure(Row::First),
            Err(_) => {}
        }
        cx.notify();
    }

    fn remeasure(&self, row: Row) {
        if let Some(ix) = self.rows.iter().position(|r| *r == row) {
            self.list.remeasure_items(ix..ix + 1);
        }
    }

    fn avatar(&mut self, path: &str, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        self.avatars.get(path, avatars_of, cx)
    }

    /// Index of the last message, when it is the character's: the one that can be
    /// generated again.
    fn rerollable(&self) -> Option<usize> {
        let (&index, message) = self.messages.last_key_value()?;
        (index + 1 == self.total && !message.view.is_user()).then_some(index)
    }
}

fn avatars_of(screen: &mut ChatScreen) -> &mut Avatars {
    &mut screen.avatars
}

fn area_colors(theme: &Theme) -> TextAreaColors {
    TextAreaColors {
        placeholder: theme.text2,
        selection: theme.border.opacity(0.45),
        cursor: theme.text,
    }
}

/// The smallest change from `old` to `new`: the range of `old` to replace, and how
/// many entries of `new` replace it.
fn splice_range<T: PartialEq>(old: &[T], new: &[T]) -> (Range<usize>, usize) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let room = old.len().min(new.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    (prefix..old.len() - suffix, new.len() - prefix - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splices_only_what_changed() {
        // appended at the end
        assert_eq!(splice_range(&[1, 2, 3], &[1, 2, 3, 4]), (3..3, 1));
        // older messages shown above
        assert_eq!(splice_range(&[0, 5, 6], &[0, 3, 4, 5, 6]), (1..1, 2));
        // the last message removed
        assert_eq!(splice_range(&[1, 2, 3], &[1, 2]), (2..3, 0));
        // nothing changed
        assert_eq!(splice_range(&[1, 2], &[1, 2]), (2..2, 0));
        // repeated entries do not overlap prefix and suffix
        assert_eq!(splice_range(&[1, 1], &[1, 1, 1]), (2..2, 1));
        assert_eq!(splice_range::<u8>(&[], &[]), (0..0, 0));
    }
}
