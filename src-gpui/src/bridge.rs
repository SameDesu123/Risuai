//! Messages exchanged with the page's native UI bridge (src/ts/gpui/bridge.svelte.ts).
//!
//! The Risuai engine keeps running in the webview. The page posts what the native
//! chat screen has to show (`Incoming`), and the native screen answers with the
//! user's actions (`Command`), which the page runs through the same functions as
//! its own chat screen.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::server::constant_time_eq;

/// What the page reports.
#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Incoming {
    /// The bridge has started, or started again after the page reloaded.
    Hello,
    App(Box<AppState>),
    Chat(Box<ChatUpdate>),
    Alert(Box<AlertState>),
    /// Answer to [`Command::Diag`]: how the page keeps running while out of sight.
    Diag {
        frames: u32,
        ticks: u32,
        visibility: String,
    },
}

/// Reads a message from the page. Messages without the launch's token, which only
/// the app's own main frame was given, are dropped.
pub fn parse(message: &str, token: &str) -> Option<Incoming> {
    let mut value: serde_json::Value = match serde_json::from_str(message) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("Ignoring a malformed message from the page: {error}");
            return None;
        }
    };
    let given = value
        .as_object_mut()
        .and_then(|object| object.remove("k"))
        .and_then(|k| k.as_str().map(str::to_owned))
        .unwrap_or_default();
    if token.is_empty() || !constant_time_eq(given.as_bytes(), token.as_bytes()) {
        log::warn!("Ignoring a message from the page without the launch token");
        return None;
    }
    match serde_json::from_value(value) {
        Ok(incoming) => Some(incoming),
        Err(error) => {
            log::warn!("Ignoring a message the native UI does not understand: {error}");
            None
        }
    }
}

/// Why the native screen cannot be used right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// The page has not started the bridge (yet), e.g. a build of the web UI from
    /// before the native screen existed.
    NoBridge,
    Loading,
    /// The legal notice has not been configured: the web UI shows why.
    Legal,
    /// The first-run setup has not been done.
    Setup,
    /// The custom GUI editor is open.
    Custom,
    /// The settings screen is open.
    Settings,
    /// A dialog only the web UI can show.
    WebDialog,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppState {
    pub ready: bool,
    pub reason: Option<String>,
    pub lang: String,
    pub send_with_enter: Option<bool>,
    pub ai_law: bool,
    pub settings: bool,
    pub theme: ThemeColors,
    pub strings: HashMap<String, String>,
    pub characters: Vec<CharacterEntry>,
    pub selected: i64,
    pub selected_name: String,
    pub selected_avatar: String,
    pub chats: Vec<ChatEntry>,
    pub chat_page: i64,
    pub busy: bool,
    pub user_name: String,
    pub user_avatar: String,
}

impl AppState {
    pub fn blocked(&self) -> Option<Blocked> {
        if self.ready {
            return self.settings.then_some(Blocked::Settings);
        }
        Some(match self.reason.as_deref() {
            Some("legal") => Blocked::Legal,
            Some("setup") => Blocked::Setup,
            Some("custom") => Blocked::Custom,
            _ => Blocked::Loading,
        })
    }

    pub fn sends_with_enter(&self) -> bool {
        self.send_with_enter.unwrap_or(true)
    }
}

/// Colors of the active Risuai theme, as `#rrggbb` or `#rrggbbaa`; empty when unset.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeColors {
    pub bg: String,
    pub darkbg: String,
    pub border: String,
    pub selected: String,
    pub red: String,
    pub text: String,
    pub text2: String,
    pub darkborder: String,
    pub darkbutton: String,
    pub standard: String,
    pub italic: String,
    pub bold: String,
    pub italic_bold: String,
    pub quote1: String,
    pub quote2: String,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct CharacterEntry {
    pub index: usize,
    pub name: String,
    pub avatar: String,
    pub group: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct ChatEntry {
    pub index: usize,
    pub name: String,
}

/// The messages of the open chat. Either the whole visible window (`full`), or only
/// the messages that changed since the last update.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatUpdate {
    /// Names the chat; a different key means a different chat.
    pub key: String,
    pub full: bool,
    /// Index of the first message in the window.
    pub start: usize,
    /// Number of messages in the chat.
    pub total: usize,
    pub items: Vec<MessageView>,
    /// Whether the greeting is shown above the messages.
    pub has_first: bool,
    /// The greeting, when it changed.
    pub first: Option<MessageView>,
    /// The last message is still being written.
    pub streaming: bool,
    /// Shown instead of the messages, e.g. while an archived chat loads.
    pub notice: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct MessageView {
    /// Index in the chat, or -1 for the greeting.
    pub i: i64,
    /// "user" or "char".
    pub r: String,
    /// Speaker's name.
    pub n: String,
    /// Avatar asset path.
    pub a: String,
    /// The message as stored, for copying and editing.
    pub raw: String,
    /// The rendered message.
    pub b: Vec<Block>,
    /// Short name of the model that wrote it.
    pub m: String,
    /// Is a comment.
    pub c: bool,
    /// Is excluded from the prompt.
    pub d: bool,
    /// Greeting page, counted from 1.
    pub page: u32,
    pub pages: u32,
    /// Show the AI generation notice under the greeting.
    pub warn: bool,
}

impl MessageView {
    pub fn is_user(&self) -> bool {
        self.r == "user"
    }
}

pub const BOLD: u32 = 1;
pub const ITALIC: u32 = 2;
pub const CODE: u32 = 4;
pub const STRIKE: u32 = 8;
pub const LINK: u32 = 16;
pub const MUTED: u32 = 32;
pub const UNDERLINE: u32 = 64;
pub const QUOTE1: u32 = 128;
pub const QUOTE2: u32 = 256;

/// A paragraph-like piece of a rendered message. See `Block` in blocks.ts.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Block {
    /// p, h, code, li, hr, img or sum.
    pub k: String,
    pub s: Vec<Span>,
    /// Blockquote depth.
    pub q: u32,
    /// Heading level, or list depth.
    pub l: u32,
    /// List marker.
    pub m: String,
    /// Enclosing `<details>`, outermost first.
    pub f: Vec<u32>,
    /// The `<details>` a summary toggles.
    pub id: u32,
    /// The `<details>` starts open.
    pub o: u32,
    /// Code block language.
    pub t: String,
}

/// A run of text with the same style: `[text, flags]` or `[text, flags, color]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Span {
    Colored(String, u32, String),
    Plain(String, u32),
}

impl Span {
    pub fn text(&self) -> &str {
        match self {
            Span::Colored(text, ..) | Span::Plain(text, _) => text,
        }
    }

    pub fn flags(&self) -> u32 {
        match self {
            Span::Colored(_, flags, _) | Span::Plain(_, flags) => *flags,
        }
    }

    pub fn color(&self) -> Option<&str> {
        match self {
            Span::Colored(_, _, color) if !color.is_empty() => Some(color),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct AlertState {
    /// The alert type; "web" for the ones only the web UI can show.
    pub kind: String,
    /// The web UI's type, for "web".
    #[serde(rename = "type")]
    pub web_type: String,
    pub msg: String,
    pub sub: String,
    /// Choices of a select, or suggestions of an input.
    pub options: Vec<String>,
    /// Initial text of an input.
    pub def: String,
    /// Rendered message of a markdown alert.
    pub blocks: Vec<Block>,
}

/// What the native screen asks the page to do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "c", rename_all = "camelCase")]
pub enum Command {
    /// Asks the page to send everything again.
    Hello,
    /// Whether the native screen is showing, so the page only renders for it then.
    Mode {
        native: bool,
    },
    SelectChar {
        index: usize,
    },
    SelectChat {
        index: usize,
    },
    NewChat,
    Send {
        text: String,
    },
    Continue,
    Stop,
    Reroll,
    Unreroll,
    Greeting {
        dir: i32,
    },
    Delete {
        index: usize,
    },
    Edit {
        index: usize,
        text: String,
    },
    /// Show older messages.
    More,
    AlertReply {
        msg: String,
    },
    OpenSettings,
    Diag,
}

impl Command {
    /// The script that runs this command in the page.
    pub fn script(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_else(|_| "null".into());
        crate::webview::command_script(&json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef";

    #[test]
    fn messages_need_the_token() {
        assert!(parse(r#"{"t":"hello"}"#, TOKEN).is_none());
        assert!(parse(r#"{"k":"wrong","t":"hello"}"#, TOKEN).is_none());
        assert!(parse(r#"{"k":"0123456789abcdef","t":"hello"}"#, "").is_none());
        assert!(matches!(
            parse(r#"{"k":"0123456789abcdef","t":"hello"}"#, TOKEN),
            Some(Incoming::Hello)
        ));
    }

    #[test]
    fn reads_app_state() {
        let message = r##"{"k":"0123456789abcdef","t":"app","ready":true,"reason":null,
            "lang":"ko","sendWithEnter":false,"aiLaw":false,"settings":false,
            "theme":{"bg":"#282a36","italicBold":"#ffffff"},"strings":{"newChat":"새 채팅"},
            "characters":[{"index":2,"name":"Alice","avatar":"assets/a.png","group":false}],
            "selected":2,"selectedName":"Alice","selectedAvatar":"","chats":[{"index":0,"name":"Chat 1"}],
            "chatPage":0,"busy":false,"userName":"User","userAvatar":""}"##;
        let Some(Incoming::App(app)) = parse(message, TOKEN) else {
            panic!("not an app state");
        };
        assert!(app.ready);
        assert_eq!(app.blocked(), None);
        assert!(!app.sends_with_enter());
        assert_eq!(app.theme.italic_bold, "#ffffff");
        assert_eq!(app.characters[0].index, 2);
        assert_eq!(app.strings["newChat"], "새 채팅");

        let Some(Incoming::App(app)) = parse(
            r#"{"k":"0123456789abcdef","t":"app","ready":false,"reason":"legal"}"#,
            TOKEN,
        ) else {
            panic!("not an app state");
        };
        assert_eq!(app.blocked(), Some(Blocked::Legal));
    }

    #[test]
    fn reads_chat_updates_with_spans() {
        let message = r##"{"k":"0123456789abcdef","t":"chat","key":"1\u0000a\u0000b","full":true,
            "start":0,"total":1,"hasFirst":true,"streaming":false,"notice":"",
            "first":{"i":-1,"r":"char","n":"Alice","a":"","raw":"Hi","b":[{"k":"p","s":[["Hi",0]]}],
                "page":1,"pages":2,"warn":true},
            "items":[{"i":0,"r":"user","n":"User","a":"","raw":"*waves*","m":"","t":0,"c":false,"d":false,
                "b":[{"k":"p","s":[["waves",2],["red",0,"#ff0000"]],"q":1}]}]}"##;
        let Some(Incoming::Chat(chat)) = parse(message, TOKEN) else {
            panic!("not a chat update");
        };
        assert!(chat.full);
        let first = chat.first.as_ref().unwrap();
        assert_eq!((first.page, first.pages, first.warn), (1, 2, true));
        let item = &chat.items[0];
        assert!(item.is_user());
        let block = &item.b[0];
        assert_eq!(block.q, 1);
        assert_eq!(block.s[0], Span::Plain("waves".into(), ITALIC));
        assert_eq!(block.s[1].color(), Some("#ff0000"));
    }

    #[test]
    fn commands_match_the_page_handlers() {
        let json = |command: Command| serde_json::to_string(&command).unwrap();
        assert_eq!(json(Command::Hello), r#"{"c":"hello"}"#);
        assert_eq!(
            json(Command::Mode { native: true }),
            r#"{"c":"mode","native":true}"#
        );
        assert_eq!(
            json(Command::SelectChar { index: 3 }),
            r#"{"c":"selectChar","index":3}"#
        );
        assert_eq!(json(Command::NewChat), r#"{"c":"newChat"}"#);
        assert_eq!(json(Command::Unreroll), r#"{"c":"unreroll"}"#);
        assert_eq!(
            json(Command::AlertReply { msg: "yes".into() }),
            r#"{"c":"alertReply","msg":"yes"}"#
        );
        assert_eq!(json(Command::OpenSettings), r#"{"c":"openSettings"}"#);
        let script = Command::Send {
            text: "a\u{2028}</script>".into(),
        }
        .script();
        assert!(script.starts_with("window.__risuGpui && window.__risuGpui.handle({"));
    }
}
