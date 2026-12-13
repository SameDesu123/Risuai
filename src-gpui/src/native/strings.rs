//! Text of the native chat screen. Labels the web UI also has come from the page in
//! the user's language; the few that only the native screen needs are here.

use std::collections::HashMap;

use crate::bridge::Blocked;

#[derive(Debug, Clone, Default)]
pub struct Strings {
    korean: bool,
    from_page: HashMap<String, String>,
}

impl Strings {
    pub fn new(lang: &str, from_page: HashMap<String, String>) -> Self {
        Self {
            korean: lang == "ko",
            from_page,
        }
    }

    /// A label the page translated, or its English text.
    fn page(&self, key: &str, english: &'static str) -> String {
        self.from_page
            .get(key)
            .filter(|text| !text.is_empty())
            .cloned()
            .unwrap_or_else(|| english.to_string())
    }

    fn pick(&self, english: &'static str, korean: &'static str) -> &'static str {
        if self.korean { korean } else { english }
    }

    pub fn new_chat(&self) -> String {
        self.page("newChat", "New Chat")
    }
    pub fn chat_list(&self) -> String {
        self.page("chatList", "Chat List")
    }
    pub fn characters(&self) -> String {
        self.page("character", "Character")
    }
    pub fn cancel(&self) -> String {
        self.page("cancel", "Cancel")
    }
    pub fn remove(&self) -> String {
        self.page("remove", "Remove")
    }
    pub fn edit(&self) -> String {
        self.page("edit", "Edit")
    }
    pub fn copy(&self) -> String {
        self.page("copy", "Copy")
    }
    pub fn load_more(&self) -> String {
        self.page("loadMore", "Load More")
    }
    pub fn settings(&self) -> String {
        self.page("settings", "Settings")
    }
    pub fn ai_generation_warning(&self) -> String {
        self.page(
            "aiGenerationWarning",
            "Contents will be AI generated and may contain inaccuracies or biases.",
        )
    }
    pub fn continue_response(&self) -> String {
        self.page("continueResponse", "Continue Response")
    }

    pub fn native(&self) -> &'static str {
        self.pick("Native", "네이티브")
    }
    pub fn web(&self) -> &'static str {
        self.pick("Web", "웹")
    }
    pub fn send(&self) -> &'static str {
        self.pick("Send", "보내기")
    }
    pub fn stop(&self) -> &'static str {
        self.pick("Stop", "중지")
    }
    pub fn save(&self) -> &'static str {
        self.pick("Save", "저장")
    }
    pub fn yes(&self) -> &'static str {
        self.pick("Yes", "예")
    }
    pub fn no(&self) -> &'static str {
        self.pick("No", "아니요")
    }
    pub fn ok(&self) -> &'static str {
        "OK"
    }
    pub fn placeholder(&self) -> &'static str {
        self.pick("Type a message", "메시지를 입력하세요")
    }
    pub fn no_character(&self) -> &'static str {
        self.pick(
            "Pick a character on the left, or add one in the web view.",
            "왼쪽에서 캐릭터를 고르거나, 웹 화면에서 캐릭터를 추가하세요.",
        )
    }
    pub fn empty_list(&self) -> &'static str {
        self.pick(
            "No characters yet. Add one in the web view.",
            "아직 캐릭터가 없습니다. 웹 화면에서 추가하세요.",
        )
    }
    pub fn regenerate(&self) -> &'static str {
        self.pick("Regenerate", "다시 생성")
    }
    pub fn streaming(&self) -> &'static str {
        self.pick("Writing…", "작성 중…")
    }
    pub fn comment(&self) -> &'static str {
        self.pick("Comment", "코멘트")
    }
    pub fn excluded(&self) -> &'static str {
        self.pick("Excluded from the prompt", "프롬프트에서 제외됨")
    }
    pub fn copied(&self) -> &'static str {
        self.pick("Copied", "복사했습니다")
    }

    /// Why the bar's native button does nothing right now.
    pub fn blocked(&self, blocked: Blocked) -> &'static str {
        match blocked {
            Blocked::NoBridge => self.pick(
                "This build of the web UI has no native screen. Rebuild it to use one.",
                "이 웹 UI 빌드에는 네이티브 화면이 없습니다. 다시 빌드하면 쓸 수 있습니다.",
            ),
            Blocked::Loading => self.pick("Loading…", "불러오는 중…"),
            Blocked::Legal => self.pick(
                "The web view explains what has to be set up first.",
                "먼저 설정해야 할 내용을 웹 화면에서 안내합니다.",
            ),
            Blocked::Setup => self.pick(
                "Finish the first setup in the web view.",
                "웹 화면에서 첫 설정을 마치세요.",
            ),
            Blocked::Custom => self.pick(
                "The custom GUI editor is open in the web view.",
                "웹 화면에서 사용자 지정 GUI 편집기가 열려 있습니다.",
            ),
            Blocked::Settings => self.pick(
                "Settings are open in the web view.",
                "웹 화면에서 설정이 열려 있습니다.",
            ),
            Blocked::WebDialog => self.pick(
                "Answer the dialog in the web view.",
                "웹 화면의 대화 상자에 응답하세요.",
            ),
        }
    }
}
