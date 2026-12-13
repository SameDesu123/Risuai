//! A multi-line text input, for the message box and the edit and dialog fields of the
//! native chat screen.
//!
//! It follows GPUI's own text input example, so IME composition (Korean, Japanese,
//! Chinese) goes through the platform input handler, and adds wrapping, a height that
//! grows with the text up to a limit, scrolling, up/down movement, words and undo.

use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, Element,
    ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, Font, GlobalElementId, Hsla, InspectorElementId, IntoElement, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollEvent,
    SharedString, Size, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window,
    WrappedLine, actions, div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    text_area,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocStart,
        DocEnd,
        SelectDocStart,
        SelectDocEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Enter,
        ShiftEnter,
        CtrlEnter,
        Escape,
    ]
);

const CONTEXT: &str = "RisuTextArea";
/// Edits kept for undo.
const HISTORY: usize = 200;

/// The platform's command modifier: Cmd on macOS and Ctrl elsewhere. GPUI's own
/// `secondary-` only parses when it is told the OS, which `KeyBinding::new` is not.
#[cfg(target_os = "macos")]
macro_rules! secondary {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! secondary {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

/// Binds the editing keys of every text area. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("shift-home", SelectHome, ctx),
        KeyBinding::new("shift-end", SelectEnd, ctx),
        KeyBinding::new("enter", Enter, ctx),
        KeyBinding::new("shift-enter", ShiftEnter, ctx),
        KeyBinding::new(secondary!("enter"), CtrlEnter, ctx),
        KeyBinding::new("escape", Escape, ctx),
        KeyBinding::new(secondary!("a"), SelectAll, ctx),
        KeyBinding::new(secondary!("c"), Copy, ctx),
        KeyBinding::new(secondary!("x"), Cut, ctx),
        KeyBinding::new(secondary!("v"), Paste, ctx),
        KeyBinding::new(secondary!("z"), Undo, ctx),
        KeyBinding::new(secondary!("shift-z"), Redo, ctx),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("alt-left", WordLeft, ctx),
        KeyBinding::new("alt-right", WordRight, ctx),
        KeyBinding::new("alt-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("alt-shift-right", SelectWordRight, ctx),
        KeyBinding::new("alt-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("alt-delete", DeleteWordRight, ctx),
        KeyBinding::new("cmd-left", Home, ctx),
        KeyBinding::new("cmd-right", End, ctx),
        KeyBinding::new("cmd-shift-left", SelectHome, ctx),
        KeyBinding::new("cmd-shift-right", SelectEnd, ctx),
        KeyBinding::new("cmd-up", DocStart, ctx),
        KeyBinding::new("cmd-down", DocEnd, ctx),
        KeyBinding::new("cmd-shift-up", SelectDocStart, ctx),
        KeyBinding::new("cmd-shift-down", SelectDocEnd, ctx),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-left", WordLeft, ctx),
        KeyBinding::new("ctrl-right", WordRight, ctx),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, ctx),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("ctrl-delete", DeleteWordRight, ctx),
        KeyBinding::new("ctrl-home", DocStart, ctx),
        KeyBinding::new("ctrl-end", DocEnd, ctx),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, ctx),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, ctx),
        KeyBinding::new("ctrl-y", Redo, ctx),
        KeyBinding::new("shift-insert", Paste, ctx),
        KeyBinding::new("ctrl-insert", Copy, ctx),
        KeyBinding::new("shift-delete", Cut, ctx),
    ]);
}

/// What the text area reports to the screen that owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAreaEvent {
    /// The user asked to send or save the text.
    Submit,
    /// Escape was pressed.
    Cancel,
}

/// Which of Enter and Shift+Enter submits; the other one starts a new line.
/// Ctrl+Enter (Cmd+Enter on macOS) always submits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterMode {
    /// Enter submits, as with Risuai's "send with Enter" option on.
    Submit,
    /// Enter starts a new line, Shift+Enter submits: the option off.
    ShiftSubmits,
    /// Enter starts a new line and only Ctrl+Enter submits.
    Newline,
}

/// The colors a text area paints itself with; the text color comes from the parent's style.
#[derive(Clone, Copy, Debug)]
pub struct TextAreaColors {
    pub placeholder: Hsla,
    pub selection: Hsla,
    pub cursor: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    Other,
}

struct Snapshot {
    text: String,
    selection: Range<usize>,
}

pub struct TextArea {
    focus_handle: FocusHandle,
    content: String,
    /// Bumped on every change of `content`, to tell a stale layout apart.
    revision: u64,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    enter: EnterMode,
    min_rows: usize,
    max_rows: usize,
    colors: TextAreaColors,
    layout: Option<Layout>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
    reveal_cursor: bool,
    is_selecting: bool,
    /// The x position kept while moving up and down through shorter rows.
    goal_x: Option<Pixels>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<EditKind>,
}

impl EventEmitter<TextAreaEvent> for TextArea {}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextArea {
    pub fn new(
        placeholder: impl Into<SharedString>,
        rows: Range<usize>,
        colors: TextAreaColors,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            revision: 0,
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            enter: EnterMode::Newline,
            min_rows: rows.start.max(1),
            max_rows: rows.end.max(rows.start.max(1)),
            colors,
            layout: None,
            bounds: None,
            scroll: px(0.),
            reveal_cursor: true,
            is_selecting: false,
            goal_x: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Replaces the whole text and puts the cursor at its end. Undo history is kept, so
    /// clearing the box after sending can be undone.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.replace("\r\n", "\n");
        if text == self.content {
            return;
        }
        self.record(EditKind::Other);
        self.content = text;
        self.revision += 1;
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        self.reveal_cursor = true;
        self.last_edit = None;
        cx.notify();
    }

    pub fn set_enter_mode(&mut self, enter: EnterMode) {
        self.enter = enter;
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let placeholder = placeholder.into();
        if placeholder != self.placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    pub fn set_colors(&mut self, colors: TextAreaColors, cx: &mut Context<Self>) {
        self.colors = colors;
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// The layout of the current text, if one has been painted since the last change.
    fn fresh_layout(&self) -> Option<&Layout> {
        self.layout
            .as_ref()
            .filter(|layout| layout.revision == self.revision && layout.for_text)
    }

    fn move_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.after_move(window, cx);
    }

    fn select_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.after_move(window, cx);
    }

    fn after_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.reveal_cursor = true;
        self.last_edit = None;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = range;
        self.selection_reversed = false;
        self.after_move(window, cx);
    }

    /// Saves the state before an edit, merging runs of typing or of deleting into one step.
    fn record(&mut self, kind: EditKind) {
        if kind != EditKind::Other && self.last_edit == Some(kind) {
            return;
        }
        self.undo.push(Snapshot {
            text: self.content.clone(),
            selection: self.selected_range.clone(),
        });
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_edit = Some(kind);
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked_range.is_none() {
            self.record(kind);
        }
        self.content.replace_range(range.clone(), text);
        self.revision += 1;
        let cursor = range.start + text.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        self.reveal_cursor = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn restore(&mut self, snapshot: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        self.content = snapshot.text;
        self.revision += 1;
        let len = self.content.len();
        self.selected_range = snapshot.selection.start.min(len)..snapshot.selection.end.min(len);
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        self.reveal_cursor = true;
        self.last_edit = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.content.clone(),
            selection: self.selected_range.clone(),
        }
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        previous_grapheme(&self.content, offset)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(ix, _)| (ix > offset).then_some(ix))
            .unwrap_or(self.content.len())
    }

    fn previous_word_start(&self, offset: usize) -> usize {
        let mut start = 0;
        for (ix, word) in self.content.split_word_bound_indices() {
            if ix >= offset {
                break;
            }
            if !word.trim().is_empty() {
                start = ix;
            }
        }
        start
    }

    fn next_word_end(&self, offset: usize) -> usize {
        self.content
            .split_word_bound_indices()
            .map(|(ix, word)| (ix + word.len(), word))
            .find(|(end, word)| *end > offset && !word.trim().is_empty())
            .map_or(self.content.len(), |(end, _)| end)
    }

    fn word_at(&self, offset: usize) -> Range<usize> {
        self.content
            .split_word_bound_indices()
            .map(|(ix, word)| ix..ix + word.len())
            .find(|range| {
                range.contains(&offset) || range.end == offset && offset == self.content.len()
            })
            .unwrap_or(offset..offset)
    }

    fn paragraph_at(&self, offset: usize) -> Range<usize> {
        let start = self.content[..offset].rfind('\n').map_or(0, |ix| ix + 1);
        let end = self.content[offset..]
            .find('\n')
            .map_or(self.content.len(), |ix| offset + ix);
        start..end
    }

    /// Where the row holding the cursor starts and ends, in text offsets.
    fn row_around_cursor(&self) -> Range<usize> {
        let cursor = self.cursor_offset();
        match self.fresh_layout() {
            Some(layout) => {
                let row = layout.rows[layout.row_for_offset(cursor)];
                let end = if row.last || row.end == row.start {
                    row.end
                } else {
                    previous_char(&self.content, row.end)
                };
                row.start..end
            }
            None => self.paragraph_at(cursor),
        }
    }

    fn vertical_target(&mut self, down: bool) -> usize {
        let cursor = self.cursor_offset();
        let Some(layout) = self.fresh_layout() else {
            return if down { self.content.len() } else { 0 };
        };
        let ix = layout.row_for_offset(cursor);
        let x = self
            .goal_x
            .unwrap_or_else(|| layout.position_for_offset(cursor).x);
        let target = if down {
            if ix + 1 >= layout.rows.len() {
                self.content.len()
            } else {
                layout.offset_in_row(ix + 1, x, &self.content)
            }
        } else if ix == 0 {
            0
        } else {
            layout.offset_in_row(ix - 1, x, &self.content)
        };
        self.goal_x = Some(x);
        target
    }

    fn move_vertically(
        &mut self,
        down: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.vertical_target(down);
        let goal = self.goal_x;
        if select {
            self.select_to(target, window, cx);
        } else {
            self.move_to(target, window, cx);
        }
        self.goal_x = goal;
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertically(false, false, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertically(true, false, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertically(false, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertically(true, true, window, cx);
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.previous_word_start(self.cursor_offset()), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.next_word_end(self.cursor_offset()), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.previous_word_start(self.cursor_offset()), window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.next_word_end(self.cursor_offset()), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.row_around_cursor().start, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.row_around_cursor().end, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.row_around_cursor().start, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.row_around_cursor().end, window, cx);
    }

    fn doc_start(&mut self, _: &DocStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn doc_end(&mut self, _: &DocEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn select_doc_start(
        &mut self,
        _: &SelectDocStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(0, window, cx);
    }

    fn select_doc_end(&mut self, _: &SelectDocEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_range(0..self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            previous_char(&self.content, cursor)..cursor
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.replace(range, "", EditKind::Delete, window, cx);
        }
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            cursor..self.next_boundary(cursor)
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.replace(range, "", EditKind::Delete, window, cx);
        }
    }

    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            self.previous_word_start(cursor)..cursor
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.replace(range, "", EditKind::Other, window, cx);
        }
    }

    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            cursor..self.next_word_end(cursor)
        } else {
            self.selected_range.clone()
        };
        if !range.is_empty() {
            self.replace(range, "", EditKind::Other, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace(self.selected_range.clone(), "", EditKind::Other, window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            self.replace(
                self.selected_range.clone(),
                &text,
                EditKind::Other,
                window,
                cx,
            );
        }
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(snapshot, window, cx);
        }
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(snapshot, window, cx);
        }
    }

    fn newline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replace(
            self.selected_range.clone(),
            "\n",
            EditKind::Other,
            window,
            cx,
        );
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        match self.enter {
            EnterMode::Submit => cx.emit(TextAreaEvent::Submit),
            EnterMode::ShiftSubmits | EnterMode::Newline => self.newline(window, cx),
        }
    }

    fn shift_enter(&mut self, _: &ShiftEnter, window: &mut Window, cx: &mut Context<Self>) {
        match self.enter {
            EnterMode::ShiftSubmits => cx.emit(TextAreaEvent::Submit),
            EnterMode::Submit | EnterMode::Newline => self.newline(window, cx),
        }
    }

    fn ctrl_enter(&mut self, _: &CtrlEnter, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextAreaEvent::Submit);
    }

    fn escape(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextAreaEvent::Cancel);
    }

    /// The text offset under a point in window coordinates.
    fn offset_for_point(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(layout)) = (self.bounds, self.fresh_layout()) else {
            return if self.content.is_empty() {
                0
            } else {
                self.cursor_offset()
            };
        };
        let local = point(
            position.x - bounds.left(),
            position.y - bounds.top() + self.scroll,
        );
        layout.offset_for_point(local, &self.content)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();
        let offset = self.offset_for_point(event.position);
        match event.click_count {
            2 => {
                let word = self.word_at(offset);
                self.select_range(word, window, cx);
            }
            n if n >= 3 => {
                let paragraph = self.paragraph_at(offset);
                self.select_range(paragraph, window, cx);
            }
            _ => {
                self.is_selecting = true;
                if event.modifiers.shift {
                    self.select_to(offset, window, cx);
                } else {
                    self.move_to(offset, window, cx);
                }
            }
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let offset = self.offset_for_point(event.position);
            self.select_to(offset, window, cx);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(layout), Some(bounds)) = (self.layout.as_ref(), self.bounds) else {
            return;
        };
        let max = (layout.height() - bounds.size.height).max(px(0.));
        if max <= px(0.) {
            return;
        }
        let delta = event.delta.pixel_delta(layout.line_height).y;
        let scroll = (self.scroll - delta).clamp(px(0.), max);
        // Only keep the wheel when there is room to scroll that way; otherwise the chat scrolls.
        if scroll != self.scroll {
            self.scroll = scroll;
            self.reveal_cursor = false;
            cx.stop_propagation();
            cx.notify();
        } else if (delta > px(0.) && self.scroll > px(0.)) || (delta < px(0.) && self.scroll < max)
        {
            cx.stop_propagation();
        }
        let _ = window;
    }
}

fn previous_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .rev()
        .find_map(|(ix, _)| (ix < offset).then_some(ix))
        .unwrap_or(0)
}

/// The start of the character before `offset`. Backspace removes one character rather than
/// a whole grapheme, so a Hangul syllable typed by jamo or an accent can be taken back alone.
fn previous_char(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .char_indices()
        .next_back()
        .map_or(0, |(ix, _)| ix)
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = range_from_utf16(&self.content, &range_utf16);
        actual_range.replace(range_to_utf16(&self.content, &range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: range_to_utf16(&self.content, &self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_from_utf16(&self.content, &range_utf16);
        self.select_range(range, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| range_to_utf16(&self.content, range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| range_from_utf16(&self.content, range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let text = new_text.replace("\r\n", "\n").replace('\r', "\n");
        let kind = if text.is_empty() {
            EditKind::Delete
        } else if text.chars().any(char::is_whitespace) || text.chars().count() > 1 {
            EditKind::Other
        } else {
            EditKind::Insert
        };
        self.replace(range, &text, kind, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| range_from_utf16(&self.content, range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        if self.marked_range.is_none() {
            self.record(EditKind::Insert);
        }
        self.content.replace_range(range.clone(), new_text);
        self.revision += 1;
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let start_utf16 = offset_to_utf16(&self.content, range.start);
        let inserted_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                range_from_utf16(
                    &self.content,
                    &(start_utf16 + selected.start.min(inserted_utf16)
                        ..start_utf16 + selected.end.min(inserted_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        self.goal_x = None;
        self.reveal_cursor = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.fresh_layout()?;
        let range = range_from_utf16(&self.content, &range_utf16);
        let start = layout.position_for_offset(range.start);
        let end = layout.position_for_offset(range.end);
        let origin = point(bounds.left(), bounds.top() - self.scroll);
        let end_x = if end.y == start.y { end.x } else { start.x };
        Some(Bounds::from_corners(
            point(origin.x + start.x, origin.y + start.y),
            point(origin.x + end_x, origin.y + start.y + layout.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.fresh_layout()?;
        let offset = self.offset_for_point(point);
        Some(offset_to_utf16(&self.content, offset))
    }
}

fn offset_from_utf16(text: &str, offset: usize) -> usize {
    let mut utf8 = 0;
    let mut utf16 = 0;
    for ch in text.chars() {
        if utf16 >= offset {
            break;
        }
        utf16 += ch.len_utf16();
        utf8 += ch.len_utf8();
    }
    utf8
}

fn offset_to_utf16(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    let mut utf8 = 0;
    for ch in text.chars() {
        if utf8 >= offset {
            break;
        }
        utf8 += ch.len_utf8();
        utf16 += ch.len_utf16();
    }
    utf16
}

fn range_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    offset_to_utf16(text, range.start)..offset_to_utf16(text, range.end)
}

fn range_from_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    offset_from_utf16(text, range.start)..offset_from_utf16(text, range.end)
}

/// The shaped text of one paint, with its visual rows.
struct Layout {
    revision: u64,
    /// False while the placeholder is shown.
    for_text: bool,
    line_height: Pixels,
    lines: Vec<Line>,
    rows: Vec<Row>,
}

struct Line {
    /// Offset of the line's first byte in the text.
    start: usize,
    wrapped: WrappedLine,
    top: Pixels,
}

/// One visual row: a whole line, or a piece of a wrapped one.
#[derive(Clone, Copy, Debug)]
struct Row {
    line: usize,
    start: usize,
    end: usize,
    /// Where the row starts in its unwrapped line.
    x: Pixels,
    top: Pixels,
    /// Whether this is the last row of its line.
    last: bool,
}

impl Layout {
    fn new(revision: u64, for_text: bool, line_height: Pixels, shaped: Vec<WrappedLine>) -> Self {
        let mut lines = Vec::with_capacity(shaped.len());
        let mut rows = Vec::with_capacity(shaped.len());
        let mut start = 0;
        let mut top = px(0.);
        for (line_ix, wrapped) in shaped.into_iter().enumerate() {
            let line_top = top;
            let mut row_start = 0;
            let mut row_x = px(0.);
            for boundary in wrapped.wrap_boundaries() {
                let glyph =
                    &wrapped.unwrapped_layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix];
                rows.push(Row {
                    line: line_ix,
                    start: start + row_start,
                    end: start + glyph.index,
                    x: row_x,
                    top,
                    last: false,
                });
                row_start = glyph.index;
                row_x = glyph.position.x;
                top += line_height;
            }
            let len = wrapped.len();
            rows.push(Row {
                line: line_ix,
                start: start + row_start,
                end: start + len,
                x: row_x,
                top,
                last: true,
            });
            top += line_height;
            lines.push(Line {
                start,
                wrapped,
                top: line_top,
            });
            start += len + 1;
        }
        Self {
            revision,
            for_text,
            line_height,
            lines,
            rows,
        }
    }

    fn height(&self) -> Pixels {
        self.line_height * self.rows.len().max(1) as f32
    }

    /// The row an offset is shown on. An offset where a line wraps belongs to the next row.
    fn row_for_offset(&self, offset: usize) -> usize {
        self.rows
            .partition_point(|row| row.start <= offset)
            .saturating_sub(1)
    }

    fn x_in_row(&self, row: &Row, offset: usize) -> Pixels {
        let line = &self.lines[row.line];
        line.wrapped
            .unwrapped_layout
            .x_for_index(offset.saturating_sub(line.start))
            - row.x
    }

    /// The top-left corner of the character at `offset`, relative to the text's origin.
    fn position_for_offset(&self, offset: usize) -> Point<Pixels> {
        if !self.for_text || self.rows.is_empty() {
            return point(px(0.), px(0.));
        }
        let row = self.rows[self.row_for_offset(offset)];
        point(self.x_in_row(&row, offset), row.top)
    }

    fn offset_for_point(&self, position: Point<Pixels>, text: &str) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        let ix = if position.y < px(0.) {
            0
        } else {
            ((position.y / self.line_height) as usize).min(self.rows.len() - 1)
        };
        self.offset_in_row(ix, position.x, text)
    }

    fn offset_in_row(&self, ix: usize, x: Pixels, text: &str) -> usize {
        let row = self.rows[ix];
        let line = &self.lines[row.line];
        let local = line.wrapped.unwrapped_layout.closest_index_for_x(x + row.x);
        let offset = (line.start + local)
            .clamp(row.start, row.end)
            .min(text.len());
        if !row.last && offset >= row.end && row.end > row.start {
            // Past the end of a wrapped row: stay on it rather than jump to the next one.
            previous_char(text, row.end)
        } else {
            offset
        }
    }

    fn selection_rects(&self, range: &Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        for row in &self.rows {
            let start = range.start.max(row.start);
            let end = range.end.min(row.end);
            // The selection runs past this line's end, over its newline.
            let newline = row.last && range.end > row.end && range.start <= row.end;
            if start > end || (start == end && !newline) {
                continue;
            }
            let x0 = self.x_in_row(row, start);
            let mut x1 = self.x_in_row(row, end);
            if newline {
                x1 += self.line_height * 0.35;
            }
            rects.push(Bounds::from_corners(
                point(x0, row.top),
                point(x1, row.top + self.line_height),
            ));
        }
        rects
    }
}

/// How many visual rows `text` takes at `width`.
fn count_rows(
    window: &mut Window,
    text: &str,
    font: &Font,
    font_size: Pixels,
    width: Option<Pixels>,
) -> usize {
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    match window.text_system().shape_text(
        SharedString::from(text.to_string()),
        font_size,
        &[run],
        width,
        None,
    ) {
        Ok(lines) => lines
            .iter()
            .map(|line| line.wrap_boundaries().len() + 1)
            .sum(),
        Err(_) => text.split('\n').count(),
    }
}

impl Render for TextArea {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::doc_start))
            .on_action(cx.listener(Self::doc_end))
            .on_action(cx.listener(Self::select_doc_start))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::shift_enter))
            .on_action(cx.listener(Self::ctrl_enter))
            .on_action(cx.listener(Self::escape))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(TextAreaElement { area: cx.entity() })
    }
}

struct TextAreaElement {
    area: Entity<TextArea>,
}

struct Prepainted {
    layout: Layout,
    scroll: Pixels,
    selection: Vec<Bounds<Pixels>>,
    cursor: Option<Bounds<Pixels>>,
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let font = text_style.font();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let (min_rows, max_rows) = {
            let area = self.area.read(cx);
            (area.min_rows, area.max_rows)
        };
        let area = self.area.clone();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, cx| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let text = area.read(cx).content.clone();
                let rows = if text.is_empty() {
                    1
                } else {
                    count_rows(window, &text, &font, font_size, width)
                };
                Size {
                    width: width.unwrap_or(px(0.)),
                    height: line_height * rows.clamp(min_rows, max_rows) as f32,
                }
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let area = self.area.read(cx);
        let for_text = !area.content.is_empty();
        let (text, color) = if for_text {
            (SharedString::from(area.content.clone()), text_style.color)
        } else {
            (area.placeholder.clone(), area.colors.placeholder)
        };
        let run = TextRun {
            len: text.len(),
            font: text_style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match area.marked_range.as_ref().filter(|_| for_text) {
            Some(marked) => [
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            None => vec![run],
        };
        let shaped = window
            .text_system()
            .shape_text(text, font_size, &runs, Some(bounds.size.width), None)
            .map(|lines| lines.into_iter().collect())
            .unwrap_or_default();
        let layout = Layout::new(area.revision, for_text, line_height, shaped);

        let cursor_offset = area.cursor_offset();
        let cursor_position = layout.position_for_offset(cursor_offset);
        let max_scroll = (layout.height() - bounds.size.height).max(px(0.));
        let mut scroll = area.scroll;
        if area.reveal_cursor {
            if cursor_position.y < scroll {
                scroll = cursor_position.y;
            } else if cursor_position.y + line_height > scroll + bounds.size.height {
                scroll = cursor_position.y + line_height - bounds.size.height;
            }
        }
        let scroll = scroll.clamp(px(0.), max_scroll);

        let (selection, cursor) = if !for_text {
            (
                Vec::new(),
                Some(Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(2.), line_height),
                )),
            )
        } else if area.selected_range.is_empty() {
            (
                Vec::new(),
                Some(Bounds::new(cursor_position, size(px(2.), line_height))),
            )
        } else {
            (layout.selection_rects(&area.selected_range), None)
        };
        Prepainted {
            layout,
            scroll,
            selection,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepainted: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus_handle, colors) = {
            let area = self.area.read(cx);
            (area.focus_handle.clone(), area.colors)
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.area.clone()),
            cx,
        );
        let origin = point(bounds.left(), bounds.top() - prepainted.scroll);
        let line_height = prepainted.layout.line_height;
        let focused = focus_handle.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for rect in &prepainted.selection {
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x + rect.origin.x, origin.y + rect.origin.y),
                        rect.size,
                    ),
                    colors.selection,
                ));
            }
            for line in &prepainted.layout.lines {
                let _ = line.wrapped.paint(
                    point(origin.x, origin.y + line.top),
                    line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if focused && let Some(cursor) = prepainted.cursor {
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x + cursor.origin.x, origin.y + cursor.origin.y),
                        cursor.size,
                    ),
                    colors.cursor,
                ));
            }
        });
        let layout = std::mem::replace(
            &mut prepainted.layout,
            Layout::new(0, false, line_height, Vec::new()),
        );
        let scroll = prepainted.scroll;
        self.area.update(cx, |area, _| {
            area.layout = Some(layout);
            area.bounds = Some(bounds);
            area.scroll = scroll;
            area.reveal_cursor = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_round_trip() {
        let text = "가a😀b";
        assert_eq!(offset_to_utf16(text, 3), 1);
        assert_eq!(offset_to_utf16(text, 4), 2);
        assert_eq!(offset_to_utf16(text, 8), 4);
        assert_eq!(offset_from_utf16(text, 4), 8);
        assert_eq!(range_from_utf16(text, &(1..4)), 3..8);
    }

    #[test]
    fn backspace_takes_one_character() {
        let text = "e\u{301}가";
        assert_eq!(previous_char(text, text.len()), 3);
        assert_eq!(previous_char(text, 3), 1);
        assert_eq!(previous_grapheme(text, 3), 0);
    }
}
