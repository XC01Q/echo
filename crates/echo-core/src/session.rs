use serde::{Deserialize, Serialize};

/// Complete 11-state Live Session FSM required by specification.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    #[default]
    Idle,
    Connecting,
    Ready,
    Listening,
    Processing,
    Responding,
    Paused,
    Reconnecting,
    QuotaExceeded,
    Error,
    Stopped,
}

/// Application operating modes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    #[default]
    AutoAnswer,
    ManualAnswer,
    LiveTranscription,
    MeetingAssistant,
    StudyAssistant,
    Translation,
    ScreenAssistant,
    TextAssistant,
}

/// Response formatting & length profiles.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnswerProfile {
    Quick,
    #[default]
    Short,
    Detailed,
    Technical,
    Student,
    Professional,
    Custom,
}

/// Response language selection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum LanguagePreference {
    #[default]
    Auto,
    Ukrainian,
    Russian,
    English,
    Other(String),
}

/// Stored conversation session summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub title: String,
    pub mode: AppMode,
    pub model_id: String,
    pub workspace_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub duration_secs: u64,
    pub total_tokens: u64,
}

/// Stored conversation turn / message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationTurn {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub detected_question: Option<String>,
    pub created_at: i64,
}
