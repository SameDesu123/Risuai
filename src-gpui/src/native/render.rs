//! How the chat screen looks.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, Focusable, FontWeight, Hsla,
    ObjectFit, Pixels, RenderImage, SharedString, Stateful, StyledText, Window, div, hsla, img,
    list, prelude::*, px, relative, uniform_list,
};

use super::avatars::initials;
use super::blocks::{Kind, Prepared};
use super::text_area::TextArea;
use super::theme::Theme;
use super::{ALERT_KEY, ChatScreen, FIRST_KEY, Row, Tab};
use crate::bridge::Command;

/// Widest the messages and the message box get, so lines stay readable.
const COLUMN: f32 = 860.;
const SIDEBAR: f32 = 260.;

impl Render for ChatScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let sidebar = self.sidebar_open.then(|| self.render_sidebar(cx));
        let main = if self.app.selected < 0 {
            self.render_empty()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(self.render_messages(cx))
                .child(self.render_input_bar(cx))
                .into_any_element()
        };
        let alert = self.render_alert(cx);
        let toasts = self.render_toasts();

        div()
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.bg)
            .text_color(theme.text)
            .font_family(theme.fonts.ui.clone())
            .text_size(px(15.))
            .line_height(relative(1.5))
            .children(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(main),
            )
            .children(alert)
            .children(toasts)
    }
}

impl ChatScreen {
    fn render_empty(&self) -> AnyElement {
        let text = if self.app.characters.is_empty() {
            self.strings.empty_list()
        } else {
            self.strings.no_character()
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p_8()
            .text_color(self.theme.text2)
            .child(text)
            .into_any_element()
    }

    fn render_messages(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(notice) = &self.notice {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(self.theme.text2)
                .child(notice.clone())
                .into_any_element();
        }
        list(
            self.list.clone(),
            cx.processor(|this, ix: usize, _window, cx| this.render_row(ix, cx)),
        )
        .flex_1()
        .min_h_0()
        .w_full()
        .into_any_element()
    }

    fn render_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(&row) = self.rows.get(ix) else {
            return div().into_any_element();
        };
        let (id, content): (ElementId, _) = match row {
            Row::More => ("more".into(), self.render_more(cx)),
            Row::First => ("first".into(), self.render_message(None, cx)),
            Row::Message(index) => (
                ("message", index).into(),
                self.render_message(Some(index), cx),
            ),
        };
        let last = ix + 1 == self.rows.len();
        div()
            .id(id)
            .w_full()
            .flex()
            .justify_center()
            .px_4()
            .pt(px(if ix == 0 { 16. } else { 8. }))
            .pb(px(if last { 16. } else { 8. }))
            .child(div().w_full().max_w(px(COLUMN)).child(content))
            .into_any_element()
    }

    fn render_more(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(
                text_button("load-more", self.strings.load_more(), &self.theme)
                    .on_click(emit(cx, Command::More)),
            )
            .into_any_element()
    }

    /// A message of the chat, or the greeting when `index` is `None`.
    fn render_message(&mut self, index: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let path = match index {
            Some(index) => self.messages.get(&index),
            None => self.first.as_ref(),
        }
        .map(|message| message.view.a.clone());
        let Some(path) = path else {
            return div().into_any_element();
        };
        let picture = self.avatar(&path, cx);
        let message = match index {
            Some(index) => self.messages.get(&index),
            None => self.first.as_ref(),
        };
        let Some(message) = message else {
            return div().into_any_element();
        };
        let theme = &self.theme;
        let strings = &self.strings;
        let view = &message.view;
        let busy = self.app.busy;
        let key = index.map_or(FIRST_KEY, |index| index as i64);
        let writing = self.streaming && index.is_some_and(|index| index + 1 == self.total);

        let mut header = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_baseline()
            .gap_x_2()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(view.n.clone())),
            );
        if !view.m.is_empty() {
            header = header.child(small(view.m.clone(), theme.text2));
        }
        if view.c {
            header = header.child(small(strings.comment(), theme.text2));
        }
        if view.d {
            header = header.child(small(strings.excluded(), theme.text2));
        }
        if writing {
            header = header.child(small(strings.streaming(), theme.text2));
        }

        let editing = self
            .editing
            .as_ref()
            .filter(|editing| Some(editing.index) == index);
        let body = match editing {
            Some(editing) => self.render_editor(editing.area.clone(), cx),
            _ => self
                .render_blocks(key, &message.blocks, cx)
                .into_any_element(),
        };

        let mut actions = div().flex().flex_row().flex_wrap().gap_1().child(
            text_button("copy", strings.copy(), theme).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.copy_message(index, cx)),
            ),
        );
        match index {
            Some(index) if !busy => {
                actions = actions
                    .child(
                        text_button("edit", strings.edit(), theme).on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.start_edit(index, window, cx)
                            },
                        )),
                    )
                    .child(
                        text_button("remove", strings.remove(), theme)
                            .on_click(emit(cx, Command::Delete { index })),
                    );
                if self.rerollable() == Some(index) {
                    actions = actions
                        .child(
                            text_button("unreroll", "‹", theme)
                                .on_click(emit(cx, Command::Unreroll)),
                        )
                        .child(
                            text_button("reroll", format!("{} ›", strings.regenerate()), theme)
                                .on_click(emit(cx, Command::Reroll)),
                        );
                }
            }
            None if view.pages > 1 && !busy => {
                actions = actions
                    .child(
                        text_button("greeting-previous", "‹", theme)
                            .on_click(emit(cx, Command::Greeting { dir: -1 })),
                    )
                    .child(small(format!("{}/{}", view.page, view.pages), theme.text2))
                    .child(
                        text_button("greeting-next", "›", theme)
                            .on_click(emit(cx, Command::Greeting { dir: 1 })),
                    );
            }
            _ => {}
        }

        let warning = (index.is_none() && view.warn).then(|| {
            div()
                .mt_2()
                .text_size(px(12.))
                .italic()
                .text_color(theme.text2)
                .child(strings.ai_generation_warning())
        });

        div()
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap_3()
            .when(view.d, |row| row.opacity(0.55))
            .child(self.render_avatar(picture, &view.n, px(44.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(header)
                    .child(body)
                    // The editor has its own buttons
                    .when(editing.is_none(), |column| column.child(actions))
                    .children(warning),
            )
            .into_any_element()
    }

    fn render_editor(&self, area: Entity<TextArea>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(field(theme).child(area))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(solid_button("save", self.strings.save(), theme).on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.save_edit(window, cx)),
                    ))
                    .child(
                        text_button("cancel", self.strings.cancel(), theme).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.cancel_edit(window, cx),
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The blocks of a message, without those inside closed `<details>`.
    fn render_blocks(&self, key: i64, blocks: &[Prepared], cx: &mut Context<Self>) -> Div {
        let defaults: HashMap<u32, bool> = blocks
            .iter()
            .filter_map(|block| match block.kind {
                Kind::Summary { id, open } => Some((id, open)),
                _ => None,
            })
            .collect();
        let is_open = |id: u32| {
            defaults.get(&id).copied().unwrap_or(true) != self.toggled.contains(&(key, id))
        };
        let mut column = div().w_full().flex().flex_col().gap_1p5();
        for block in blocks {
            if !block.folds.iter().all(|&id| is_open(id)) {
                continue;
            }
            let open = match block.kind {
                Kind::Summary { id, .. } => is_open(id),
                _ => false,
            };
            column = column.child(self.render_block(key, block, open, cx));
        }
        column
    }

    fn render_block(
        &self,
        key: i64,
        block: &Prepared,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let text = || {
            StyledText::new(block.text.clone())
                .with_highlights(block.highlights.iter().cloned())
                .with_font_family_overrides(block.mono.iter().cloned())
        };
        let mut element =
            match &block.kind {
                Kind::Paragraph => div().w_full().child(text()).into_any_element(),
                Kind::Heading(level) => div()
                    .w_full()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(match level {
                        1 => 24.,
                        2 => 20.,
                        3 => 18.,
                        _ => 16.,
                    }))
                    .child(text())
                    .into_any_element(),
                Kind::Code(language) => div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(6.))
                    .bg(theme.darkbg)
                    .border_1()
                    .border_color(theme.darkborder)
                    .when(!language.is_empty(), |code| {
                        code.child(small(language.clone(), theme.text2))
                    })
                    .child(
                        div()
                            .font_family(theme.fonts.mono.clone())
                            .text_size(px(13.))
                            .child(text()),
                    )
                    .into_any_element(),
                Kind::Item { depth, marker } => div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .pl(px(depth.saturating_sub(1).min(8) as f32 * 18.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme.text2)
                            .child(marker.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(text()))
                    .into_any_element(),
                Kind::Rule => div()
                    .w_full()
                    .h(px(1.))
                    .my_1()
                    .bg(theme.darkborder)
                    .into_any_element(),
                Kind::Image => div()
                    .w_full()
                    .italic()
                    .text_color(theme.text2)
                    .child(text())
                    .into_any_element(),
                Kind::Summary { id, .. } => {
                    let id = *id;
                    div()
                        .id(("fold", id as usize))
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .cursor_pointer()
                        .child(div().flex_none().text_color(theme.text2).child(if open {
                            "▾"
                        } else {
                            "▸"
                        }))
                        .child(div().flex_1().min_w_0().child(text()))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.toggle_fold(key, id, cx)
                        }))
                        .into_any_element()
                }
            };
        for _ in 0..block.quote.min(6) {
            element = div()
                .w_full()
                .pl_3()
                .border_l_2()
                .border_color(theme.darkborder)
                .child(element)
                .into_any_element();
        }
        element
    }

    fn render_avatar(
        &self,
        picture: Option<Arc<RenderImage>>,
        name: &str,
        size: Pixels,
    ) -> AnyElement {
        match picture {
            Some(picture) => img(picture)
                .size(size)
                .flex_none()
                .rounded(px(8.))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .size(size)
                .flex_none()
                .rounded(px(8.))
                .bg(self.theme.darkbutton)
                .flex()
                .items_center()
                .justify_center()
                .text_size(size * 0.4)
                .font_weight(FontWeight::BOLD)
                .child(initials(name))
                .into_any_element(),
        }
    }

    fn render_input_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let strings = &self.strings;
        let busy = self.app.busy;
        let action = if busy {
            solid_button("stop", strings.stop(), theme).on_click(emit(cx, Command::Stop))
        } else {
            solid_button("send", strings.send(), theme)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.send(window, cx)))
        };
        div()
            .w_full()
            .flex_none()
            .flex()
            .justify_center()
            .px_4()
            .pt_2()
            .pb_4()
            .child(
                div()
                    .w_full()
                    .max_w(px(COLUMN))
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap_2()
                    .child(
                        field(theme)
                            .id("message-box")
                            .flex_1()
                            .min_w_0()
                            // Clicks on the padding around the text
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.input.focus_handle(cx).focus(window, cx)
                            }))
                            .child(self.input.clone()),
                    )
                    .when(!busy, |bar| {
                        bar.child(
                            text_button("continue", strings.continue_response(), theme)
                                .py(px(8.))
                                .on_click(emit(cx, Command::Continue)),
                        )
                    })
                    .child(action),
            )
            .into_any_element()
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let tabs = div()
            .flex_none()
            .flex()
            .flex_row()
            .gap_1()
            .p_2()
            .border_b_1()
            .border_color(theme.darkborder)
            .child(
                tab_button(
                    "tab-characters",
                    self.strings.characters(),
                    self.tab == Tab::Characters,
                    &theme,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.tab = Tab::Characters;
                    cx.notify();
                })),
            )
            .when(self.app.selected >= 0, |tabs| {
                tabs.child(
                    tab_button(
                        "tab-chats",
                        self.strings.chat_list(),
                        self.tab == Tab::Chats,
                        &theme,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.tab = Tab::Chats;
                        cx.notify();
                    })),
                )
            });
        let body = match self.tab {
            Tab::Characters if self.app.characters.is_empty() => div()
                .p_4()
                .text_size(px(13.))
                .text_color(theme.text2)
                .child(self.strings.empty_list())
                .into_any_element(),
            Tab::Characters => uniform_list(
                "characters",
                self.app.characters.len(),
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    this.render_characters(range, cx)
                }),
            )
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2()
            .py_1()
            .into_any_element(),
            Tab::Chats => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div().flex_none().p_2().child(
                        solid_button("new-chat", self.strings.new_chat(), &theme)
                            .w_full()
                            .on_click(emit(cx, Command::NewChat)),
                    ),
                )
                .child(
                    uniform_list(
                        "chats",
                        self.app.chats.len(),
                        cx.processor(|this, range: Range<usize>, _window, cx| {
                            this.render_chats(range, cx)
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px_2(),
                )
                .into_any_element(),
        };
        div()
            .w(px(SIDEBAR))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.darkbg)
            .border_r_1()
            .border_color(theme.darkborder)
            .text_size(px(14.))
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    fn render_characters(
        &mut self,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::with_capacity(range.len());
        for n in range {
            let Some(entry) = self.app.characters.get(n) else {
                continue;
            };
            let (index, name, avatar) = (entry.index, entry.name.clone(), entry.avatar.clone());
            let picture = self.avatar(&avatar, cx);
            let selected = i64::try_from(index).is_ok_and(|index| index == self.app.selected);
            rows.push(
                list_row(("character", n), selected, &self.theme)
                    .h(px(48.))
                    .child(self.render_avatar(picture, &name, px(32.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(name)),
                    )
                    .on_click(emit(cx, Command::SelectChar { index }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn render_chats(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::with_capacity(range.len());
        for n in range {
            let Some(entry) = self.app.chats.get(n) else {
                continue;
            };
            let index = entry.index;
            let current = i64::try_from(index).is_ok_and(|index| index == self.app.chat_page);
            rows.push(
                list_row(("chat", n), current, &self.theme)
                    .h(px(36.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(entry.name.clone())),
                    )
                    .on_click(emit(cx, Command::SelectChat { index }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn render_alert(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let alert = self.alert.as_ref()?;
        let theme = &self.theme;
        let strings = &self.strings;
        let state = &alert.state;
        let kind = state.kind.as_str();
        let mut card = div()
            .id("alert")
            .w_full()
            .max_w(px(520.))
            .max_h(relative(0.85))
            .overflow_y_scroll()
            .mx_4()
            .p_5()
            .rounded(px(10.))
            .bg(theme.bg)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap_3();
        if kind == "markdown" {
            card = card.child(self.render_blocks(ALERT_KEY, &alert.blocks, cx));
        } else if !state.msg.is_empty() {
            card = card.child(
                div()
                    .when(kind == "error", |text| text.text_color(theme.red))
                    .when(kind == "select", |text| text.font_weight(FontWeight::BOLD))
                    .child(SharedString::from(state.msg.clone())),
            );
        }
        if !state.sub.is_empty() {
            card = card.child(small(state.sub.clone(), theme.text2));
        }
        match kind {
            "ask" => {
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(
                            text_button("no", strings.no(), theme)
                                .py(px(6.))
                                .on_click(reply(cx, "no")),
                        )
                        .child(
                            solid_button("yes", strings.yes(), theme).on_click(reply(cx, "yes")),
                        ),
                );
            }
            "select" => {
                let mut options = div().flex().flex_col().gap_1();
                for (n, option) in state.options.iter().enumerate() {
                    options = options.child(
                        solid_button(("option", n), option.clone(), theme)
                            .w_full()
                            .on_click(reply(cx, n.to_string())),
                    );
                }
                card = card.child(options);
            }
            "input" => {
                if let Some((area, _)) = &alert.input {
                    card = card.child(field(theme).child(area.clone()));
                    if !state.options.is_empty() {
                        let mut suggestions = div().flex().flex_row().flex_wrap().gap_1();
                        for (n, option) in state.options.iter().enumerate() {
                            let area = area.clone();
                            let option = option.clone();
                            suggestions = suggestions.child(
                                text_button(("suggestion", n), option.clone(), theme).on_click(
                                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                        area.update(cx, |area, cx| {
                                            area.set_text(&option, cx);
                                            area.focus(window, cx);
                                        })
                                    },
                                ),
                            );
                        }
                        card = card.child(suggestions);
                    }
                    let area = area.clone();
                    card = card.child(div().flex().justify_end().child(
                        solid_button("ok", strings.ok(), theme).on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                let text = area.read(cx).text().to_string();
                                this.reply_alert(text, window, cx)
                            },
                        )),
                    ));
                }
            }
            // Closed by the page when the work is done
            "wait" | "progress" => {}
            _ => {
                card = card.child(
                    div()
                        .flex()
                        .justify_end()
                        .child(solid_button("ok", strings.ok(), theme).on_click(reply(cx, ""))),
                );
            }
        }
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.55))
                .occlude()
                .child(card)
                .into_any_element(),
        )
    }

    fn render_toasts(&self) -> Option<AnyElement> {
        if self.toasts.is_empty() {
            return None;
        }
        let theme = &self.theme;
        Some(
            div()
                .absolute()
                .bottom(px(96.))
                .left_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .children(self.toasts.iter().map(|toast| {
                    div()
                        .px_4()
                        .py_2()
                        .rounded(px(8.))
                        .bg(theme.darkbutton)
                        .border_1()
                        .border_color(theme.border)
                        .text_size(px(13.))
                        .child(toast.text.clone())
                }))
                .into_any_element(),
        )
    }
}

/// A click handler that sends `command` to the page.
fn emit(
    cx: &Context<ChatScreen>,
    command: Command,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(command.clone()))
}

/// A click handler that answers the open dialog with `msg`.
fn reply(
    cx: &Context<ChatScreen>,
    msg: impl Into<String>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let msg = msg.into();
    cx.listener(move |this, _: &ClickEvent, window, cx| this.reply_alert(msg.clone(), window, cx))
}

/// The frame around a text area.
fn field(theme: &Theme) -> Div {
    div()
        .w_full()
        .px_3()
        .py_2()
        .rounded(px(8.))
        .bg(theme.darkbg)
        .border_1()
        .border_color(theme.darkborder)
}

fn small(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .text_size(px(12.))
        .text_color(color)
        .child(text.into())
}

pub(crate) fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let (hover_bg, hover_text) = (theme.selected, theme.text);
    div()
        .id(id)
        .flex_none()
        .px_2()
        .py(px(2.))
        .rounded(px(4.))
        .text_size(px(12.))
        .text_color(theme.text2)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg).text_color(hover_text))
        .child(label.into())
}

fn solid_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let hover = theme.selected;
    div()
        .id(id)
        .flex_none()
        .flex()
        .justify_center()
        .px_3()
        .py(px(6.))
        .rounded(px(6.))
        .bg(theme.darkbutton)
        .border_1()
        .border_color(theme.darkborder)
        .text_size(px(14.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(label.into())
}

pub(crate) fn tab_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let hover = theme.selected;
    div()
        .id(id)
        .flex_1()
        .flex()
        .justify_center()
        .px_2()
        .py(px(4.))
        .rounded(px(6.))
        .text_size(px(13.))
        .cursor_pointer()
        .text_color(if active { theme.text } else { theme.text2 })
        .when(active, |tab| tab.bg(theme.selected))
        .hover(move |style| style.bg(hover))
        .child(label.into())
}

/// An entry of the character or chat list.
fn list_row(id: impl Into<ElementId>, selected: bool, theme: &Theme) -> Stateful<Div> {
    let hover = theme.selected.opacity(0.6);
    div()
        .id(id)
        .w_full()
        .px_2()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(px(6.))
        .cursor_pointer()
        .when(selected, |row| row.bg(theme.selected))
        .when(!selected, |row| row.hover(move |style| style.bg(hover)))
}
