use crate::whisper::sanitize_whisper_transcript;
use echo_core::{ChatMessage, ChatRole, LocalSttSettings};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const MIN_MEANINGFUL_CHARS: usize = 4;
const DEFAULT_MAX_TURNS: usize = 12;
const DEFAULT_MAX_CHARS: usize = 16_000;
const DEFAULT_DEBOUNCE_MS: u32 = 900;
const DEFAULT_DEDUP_WINDOW_MS: u64 = 30_000;
const MAX_DEDUP_ENTRIES: usize = 32;

/// High-level conversational intent classified from a finalized transcript utterance.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IntentKind {
    Question,
    HelpRequest,
    Statement,
    Ignore,
}

/// Detailed classification result returned by [`QuestionDetector::analyze`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DetectionResult {
    pub intent: IntentKind,
    pub should_answer: bool,
    pub cleaned_text: String,
    pub normalized_key: String,
    pub detected_language: Option<String>,
    pub confidence: f32,
}

/// Multilingual (`EN` / `UK` / `RU`) question and help-request intent detector.
///
/// Goes beyond trailing `?` punctuation to detect spoken English, Ukrainian, and Russian
/// interrogatives and imperative help/explanation requests while filtering out short
/// fragments (`< 4` chars) and Whisper noise tags (`[BLANK_AUDIO]`, `(silence)`, etc.).
pub struct QuestionDetector;

impl QuestionDetector {
    /// Analyze a raw transcript utterance and classify its conversational intent.
    pub fn analyze(raw: &str) -> DetectionResult {
        let cleaned = sanitize_whisper_transcript(raw);
        let char_count = cleaned.chars().count();
        let alnum_count = cleaned.chars().filter(|c| c.is_alphanumeric()).count();

        if char_count < MIN_MEANINGFUL_CHARS || alnum_count < MIN_MEANINGFUL_CHARS {
            return DetectionResult {
                intent: IntentKind::Ignore,
                should_answer: false,
                cleaned_text: String::new(),
                normalized_key: String::new(),
                detected_language: None,
                confidence: 0.0,
            };
        }

        let normalized_key = normalize_dedup_key(&cleaned);
        let detected_language = detect_language_hint(&cleaned);

        // 1. Explicit question mark anywhere in a meaningful utterance.
        if cleaned.contains('?') {
            return DetectionResult {
                intent: IntentKind::Question,
                should_answer: true,
                cleaned_text: cleaned,
                normalized_key,
                detected_language,
                confidence: 0.95,
            };
        }

        let lower = cleaned.to_lowercase();
        let stripped = strip_leading_fillers(&lower);

        // 2. Multilingual interrogative openers / phrases (EN / UK / RU).
        if matches_interrogative(stripped) || matches_embedded_question(&lower) {
            return DetectionResult {
                intent: IntentKind::Question,
                should_answer: true,
                cleaned_text: cleaned,
                normalized_key,
                detected_language,
                confidence: 0.85,
            };
        }

        // 3. Multilingual imperative help / interview / explanation requests (EN / UK / RU).
        if matches_help_request(stripped) || matches_embedded_help_request(&lower) {
            return DetectionResult {
                intent: IntentKind::HelpRequest,
                should_answer: true,
                cleaned_text: cleaned,
                normalized_key,
                detected_language,
                confidence: 0.80,
            };
        }

        DetectionResult {
            intent: IntentKind::Statement,
            should_answer: false,
            cleaned_text: cleaned,
            normalized_key,
            detected_language,
            confidence: 0.5,
        }
    }
}

/// Normalize a transcript string into a punctuation-free, lowercase key for deduplication.
pub fn normalize_dedup_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn detect_language_hint(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let mut has_cyrillic = false;
    let mut has_latin = false;
    let mut has_uk_unique = false;
    let mut has_ru_unique = false;

    for ch in lower.chars() {
        if matches!(ch, 'і' | 'ї' | 'є' | 'ґ') {
            has_uk_unique = true;
            has_cyrillic = true;
        } else if matches!(ch, 'ы' | 'э' | 'ё' | 'ъ') {
            has_ru_unique = true;
            has_cyrillic = true;
        } else if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            has_cyrillic = true;
        } else if ch.is_ascii_alphabetic() {
            has_latin = true;
        }
    }

    if has_uk_unique {
        return Some("uk".to_string());
    }
    if has_ru_unique {
        return Some("ru".to_string());
    }
    if has_cyrillic {
        const UK_MARKERS: &[&str] = &[
            "що",
            "як",
            "чому",
            "навіщо",
            "коли",
            "хто",
            "будь ласка",
            "поясни",
            "розкажи",
            "допоможи",
            "підкажи",
            "скільки",
            "чи ",
        ];
        if UK_MARKERS.iter().any(|w| has_word_or_prefix(&lower, w)) {
            return Some("uk".to_string());
        }
        return Some("ru".to_string());
    }
    if has_latin {
        return Some("en".to_string());
    }
    None
}

fn strip_leading_fillers(lower: &str) -> &str {
    const FILLERS: &[&str] = &[
        "hey",
        "hi",
        "hello",
        "so",
        "well",
        "okay",
        "ok",
        "um",
        "uh",
        "actually",
        "basically",
        "please",
        "excuse me",
        "ну",
        "а",
        "і",
        "и",
        "отже",
        "тобто",
        "слухай",
        "слухайте",
        "будь ласка",
        "короче",
        "слушай",
        "слушайте",
        "пожалуйста",
        "извини",
        "извините",
        "вибач",
        "вибачте",
        "скажи",
        "скажіть",
        "скажите",
    ];

    let mut cur = lower.trim_start_matches(|c: char| !c.is_alphanumeric());
    // Iteratively peel up to 3 leading conversational fillers.
    for _ in 0..3 {
        let mut matched = false;
        for &filler in FILLERS {
            if let Some(rest) = strip_word_prefix(cur, filler) {
                let next = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
                if !next.is_empty() {
                    cur = next;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            break;
        }
    }
    cur
}

fn strip_word_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(prefix)?;
    if rest.is_empty() {
        return Some(rest);
    }
    let next = rest.chars().next()?;
    if next.is_alphanumeric() {
        None
    } else {
        Some(rest)
    }
}

fn has_word_or_prefix(text: &str, phrase: &str) -> bool {
    let trimmed = phrase.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = text[start..].find(trimmed) {
        let abs = start + rel;
        let before_ok = abs == 0
            || !text[..abs]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        let after_idx = abs + trimmed.len();
        let after_ok = after_idx == text.len()
            || !text[after_idx..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
        if before_ok && after_ok {
            return true;
        }
        start = abs + trimmed.chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn matches_interrogative(stripped: &str) -> bool {
    const PREFIXES: &[&str] = &[
        // English interrogatives & auxiliary inversions
        "what",
        "what's",
        "whats",
        "why",
        "how",
        "when",
        "where",
        "who",
        "whose",
        "whom",
        "which",
        "can you",
        "could you",
        "would you",
        "will you",
        "do you",
        "did you",
        "does",
        "is there",
        "is it",
        "is this",
        "are there",
        "are you",
        "should i",
        "should we",
        "have you",
        "has anyone",
        "does anyone",
        "may i",
        // Ukrainian interrogatives
        "що",
        "як",
        "чому",
        "навіщо",
        "де",
        "куди",
        "звідки",
        "коли",
        "хто",
        "кого",
        "кому",
        "чий",
        "чия",
        "чиє",
        "який",
        "яка",
        "яке",
        "які",
        "скільки",
        "чи можеш",
        "чи можете",
        "чи можна",
        "чи є",
        "чи ти",
        "чи ви",
        "в чому",
        "у чому",
        "яким чином",
        "що таке",
        "як працює",
        "як це",
        // Russian interrogatives
        "что",
        "как",
        "почему",
        "зачем",
        "где",
        "куда",
        "откуда",
        "когда",
        "кто",
        "чей",
        "чья",
        "чьё",
        "чье",
        "какой",
        "какая",
        "какое",
        "какие",
        "сколько",
        "можешь ли",
        "можете ли",
        "можно ли",
        "есть ли",
        "в чём",
        "в чем",
        "каким образом",
        "что такое",
        "как работает",
        "как это",
    ];

    PREFIXES
        .iter()
        .any(|p| strip_word_prefix(stripped, p).is_some())
}

fn matches_embedded_question(lower: &str) -> bool {
    const PHRASES: &[&str] = &[
        // English
        "can you explain",
        "could you explain",
        "could you clarify",
        "do you know",
        "how does",
        "how do i",
        "how would you",
        "what is the difference",
        "what are the differences",
        "i have a question",
        // Ukrainian
        "чи можеш пояснити",
        "чи можете пояснити",
        "в чому різниця",
        "у чому різниця",
        "що таке",
        "як працює",
        "у мене є питання",
        // Russian
        "можешь объяснить",
        "можете объяснить",
        "в чём разница",
        "в чем разница",
        "что такое",
        "как работает",
        "у меня есть вопрос",
    ];

    PHRASES.iter().any(|p| has_word_or_prefix(lower, p))
}

fn matches_help_request(stripped: &str) -> bool {
    const PREFIXES: &[&str] = &[
        // English imperatives
        "explain",
        "describe",
        "tell me",
        "walk me through",
        "compare",
        "define",
        "help me",
        "give me an example",
        "show me",
        "summarize",
        "clarify",
        "elaborate",
        "list the",
        // Ukrainian imperatives
        "поясни",
        "поясніть",
        "розкажи",
        "розкажіть",
        "опиши",
        "опишіть",
        "порівняй",
        "порівняйте",
        "допоможи",
        "допоможіть",
        "підкажи",
        "підкажіть",
        "наведи приклад",
        "наведіть приклад",
        "узагальни",
        "підсумуй",
        // Russian imperatives
        "объясни",
        "объясните",
        "расскажи",
        "расскажите",
        "опиши",
        "опишите",
        "сравни",
        "сравните",
        "помоги",
        "помогите",
        "подскажи",
        "подскажите",
        "приведи пример",
        "приведите пример",
        "резюмируй",
        "подведи итог",
    ];

    PREFIXES
        .iter()
        .any(|p| strip_word_prefix(stripped, p).is_some())
}

fn matches_embedded_help_request(lower: &str) -> bool {
    const PHRASES: &[&str] = &[
        "tell me about",
        "walk me through",
        "help me understand",
        "поясни будь ласка",
        "допоможи розібратися",
        "объясни пожалуйста",
        "помоги разобраться",
    ];
    PHRASES.iter().any(|p| has_word_or_prefix(lower, p))
}

/// Configuration for [`ConversationContextManager`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextConfig {
    pub max_turns: usize,
    pub max_chars: usize,
    pub debounce_ms: u32,
    pub dedup_window_ms: u64,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            max_turns: DEFAULT_MAX_TURNS,
            max_chars: DEFAULT_MAX_CHARS,
            debounce_ms: DEFAULT_DEBOUNCE_MS,
            dedup_window_ms: DEFAULT_DEDUP_WINDOW_MS,
        }
    }
}

impl From<&LocalSttSettings> for ContextConfig {
    fn from(settings: &LocalSttSettings) -> Self {
        Self {
            max_turns: settings.context_window_turns.max(1),
            max_chars: DEFAULT_MAX_CHARS,
            debounce_ms: settings.question_debounce_ms,
            dedup_window_ms: DEFAULT_DEDUP_WINDOW_MS,
        }
    }
}

/// A single bounded conversational turn stored by [`ConversationContextManager`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConversationTurn {
    pub role: ChatRole,
    pub text: String,
    pub timestamp_ms: i64,
    pub language: Option<String>,
}

/// Action decision produced when ingesting a finalized STT transcript into [`ConversationContextManager`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptDecision {
    /// Utterance was empty, tiny (`< 4` chars), or Whisper noise marker.
    Ignored,
    /// Statement stored in rolling conversation context, no automatic LLM answer triggered.
    ContextOnly {
        cleaned_text: String,
        detected_language: Option<String>,
    },
    /// Question/help request suppressed because an identical normalized question was recently answered.
    DuplicateSuppressed { cleaned_text: String },
    /// Question/help request held back because it arrived within `debounce_ms` of the previous trigger.
    Debounced { cleaned_text: String },
    /// Ready to trigger an LLM answer with the rolling conversation history.
    TriggerAnswer {
        question: String,
        detected_language: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct DedupRecord {
    normalized_key: String,
    triggered_at_ms: i64,
}

/// Bounded rolling conversation context manager with multilingual question detection,
/// debounce, normalized deduplication, and `clear()`.
#[derive(Debug, Clone)]
pub struct ConversationContextManager {
    config: ContextConfig,
    turns: VecDeque<ConversationTurn>,
    total_chars: usize,
    recent_triggers: VecDeque<DedupRecord>,
    last_trigger_ms: Option<i64>,
}

impl ConversationContextManager {
    pub fn new(config: ContextConfig) -> Self {
        Self {
            config: ContextConfig {
                max_turns: config.max_turns.max(1),
                max_chars: config.max_chars.max(64),
                debounce_ms: config.debounce_ms,
                dedup_window_ms: config.dedup_window_ms,
            },
            turns: VecDeque::new(),
            total_chars: 0,
            recent_triggers: VecDeque::new(),
            last_trigger_ms: None,
        }
    }

    pub fn from_local_stt_settings(settings: &LocalSttSettings) -> Self {
        Self::new(ContextConfig::from(settings))
    }

    /// Update limits live and immediately enforce bounded eviction.
    pub fn update_config(&mut self, config: ContextConfig) {
        self.config = ContextConfig {
            max_turns: config.max_turns.max(1),
            max_chars: config.max_chars.max(64),
            debounce_ms: config.debounce_ms,
            dedup_window_ms: config.dedup_window_ms,
        };
        self.enforce_bounds();
    }

    /// Ingest a finalized STT transcript, update bounded history, and decide whether to trigger an answer.
    pub fn ingest_transcript(&mut self, raw_text: &str, timestamp_ms: i64) -> TranscriptDecision {
        let detection = QuestionDetector::analyze(raw_text);
        if detection.intent == IntentKind::Ignore {
            return TranscriptDecision::Ignored;
        }

        // Always retain meaningful user turns in bounded context so follow-up questions have context.
        self.push_turn(
            ChatRole::User,
            detection.cleaned_text.clone(),
            timestamp_ms,
            detection.detected_language.clone(),
        );

        if !detection.should_answer {
            return TranscriptDecision::ContextOnly {
                cleaned_text: detection.cleaned_text,
                detected_language: detection.detected_language,
            };
        }

        self.prune_dedup(timestamp_ms);

        // Normalized deduplication avoids answering repeat questions back-to-back.
        if self
            .recent_triggers
            .iter()
            .any(|rec| rec.normalized_key == detection.normalized_key)
        {
            return TranscriptDecision::DuplicateSuppressed {
                cleaned_text: detection.cleaned_text,
            };
        }

        // Debounce prevents overlapping rapid-fire LLM invocations.
        if let Some(last_ts) = self.last_trigger_ms {
            let elapsed = timestamp_ms.saturating_sub(last_ts);
            if elapsed >= 0 && elapsed < i64::from(self.config.debounce_ms) {
                return TranscriptDecision::Debounced {
                    cleaned_text: detection.cleaned_text,
                };
            }
        }

        self.last_trigger_ms = Some(timestamp_ms);
        if self.recent_triggers.len() >= MAX_DEDUP_ENTRIES {
            self.recent_triggers.pop_front();
        }
        self.recent_triggers.push_back(DedupRecord {
            normalized_key: detection.normalized_key,
            triggered_at_ms: timestamp_ms,
        });

        TranscriptDecision::TriggerAnswer {
            question: detection.cleaned_text,
            detected_language: detection.detected_language,
        }
    }

    /// Append a completed assistant response into the bounded rolling history.
    pub fn record_assistant_reply(&mut self, text: impl Into<String>, timestamp_ms: i64) {
        let trimmed = text.into().trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.push_turn(ChatRole::Assistant, trimmed, timestamp_ms, None);
    }

    /// Manually record a user message into rolling context (e.g., manual prompt or Answer Now).
    pub fn record_user_turn(
        &mut self,
        text: impl Into<String>,
        timestamp_ms: i64,
        language: Option<String>,
    ) {
        let trimmed = text.into().trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.push_turn(ChatRole::User, trimmed, timestamp_ms, language);
    }

    /// Build `Vec<echo_core::ChatMessage>` from the bounded rolling context ready for `TextGenerationRequest`.
    pub fn build_chat_messages(&self) -> Vec<ChatMessage> {
        self.turns
            .iter()
            .map(|t| ChatMessage::text(t.role, t.text.clone()))
            .collect()
    }

    /// Snapshot of all turns currently in the rolling window (oldest first).
    pub fn turns(&self) -> Vec<ConversationTurn> {
        self.turns.iter().cloned().collect()
    }

    /// Current number of turns in the rolling window.
    pub fn turn_count(&self) -> usize {
        self.turns.len()
    }

    /// Current total UTF-8 character count across all stored turns.
    pub fn total_chars(&self) -> usize {
        self.total_chars
    }

    /// Clear all conversation history, deduplication keys, and debounce state.
    pub fn clear(&mut self) {
        self.turns.clear();
        self.total_chars = 0;
        self.recent_triggers.clear();
        self.last_trigger_ms = None;
    }

    fn push_turn(
        &mut self,
        role: ChatRole,
        mut text: String,
        timestamp_ms: i64,
        language: Option<String>,
    ) {
        if text.chars().count() > self.config.max_chars {
            text = truncate_chars(&text, self.config.max_chars);
        }
        let char_len = text.chars().count();
        self.turns.push_back(ConversationTurn {
            role,
            text,
            timestamp_ms,
            language,
        });
        self.total_chars = self.total_chars.saturating_add(char_len);
        self.enforce_bounds();
    }

    fn enforce_bounds(&mut self) {
        while self.turns.len() > self.config.max_turns {
            if let Some(evicted) = self.turns.pop_front() {
                self.total_chars = self
                    .total_chars
                    .saturating_sub(evicted.text.chars().count());
            }
        }
        while self.total_chars > self.config.max_chars && self.turns.len() > 1 {
            if let Some(evicted) = self.turns.pop_front() {
                self.total_chars = self
                    .total_chars
                    .saturating_sub(evicted.text.chars().count());
            }
        }
        if let Some(only) = self.turns.front_mut()
            && only.text.chars().count() > self.config.max_chars
        {
            only.text = truncate_chars(&only.text, self.config.max_chars);
            self.total_chars = only.text.chars().count();
        }
    }

    fn prune_dedup(&mut self, now_ms: i64) {
        let window = self.config.dedup_window_ms as i64;
        while let Some(front) = self.recent_triggers.front() {
            if now_ms.saturating_sub(front.triggered_at_ms) > window {
                self.recent_triggers.pop_front();
            } else {
                break;
            }
        }
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_english_ukrainian_and_russian_questions_without_question_mark() {
        // English interrogative & imperative
        let en_q = QuestionDetector::analyze("So what is the difference between Rc and Arc");
        assert!(en_q.should_answer);
        assert_eq!(en_q.intent, IntentKind::Question);
        assert_eq!(en_q.detected_language.as_deref(), Some("en"));

        let en_help = QuestionDetector::analyze("Please explain how Tokio work stealing works");
        assert!(en_help.should_answer);
        assert_eq!(en_help.intent, IntentKind::HelpRequest);

        // Ukrainian interrogative & imperative (no '?')
        let uk_q = QuestionDetector::analyze("Ну чому виникає deadlock у багатопоточності");
        assert!(uk_q.should_answer);
        assert_eq!(uk_q.intent, IntentKind::Question);
        assert_eq!(uk_q.detected_language.as_deref(), Some("uk"));

        let uk_help = QuestionDetector::analyze("Поясни будь ласка різницю між TCP та UDP");
        assert!(uk_help.should_answer);
        assert_eq!(uk_help.intent, IntentKind::HelpRequest);
        assert_eq!(uk_help.detected_language.as_deref(), Some("uk"));

        // Russian interrogative & imperative (no '?')
        let ru_q = QuestionDetector::analyze("А как работает сборщик мусора в Go");
        assert!(ru_q.should_answer);
        assert_eq!(ru_q.intent, IntentKind::Question);
        assert_eq!(ru_q.detected_language.as_deref(), Some("ru"));

        let ru_help = QuestionDetector::analyze("Объясни пожалуйста паттерн Circuit Breaker");
        assert!(ru_help.should_answer);
        assert_eq!(ru_help.intent, IntentKind::HelpRequest);
        assert_eq!(ru_help.detected_language.as_deref(), Some("ru"));
    }

    #[test]
    fn filters_whisper_noise_tags_and_tiny_fragments() {
        for raw in [
            "",
            "   ",
            "ok",
            "uh?",
            "[BLANK_AUDIO]",
            "(silence)",
            "[MUSIC] ... [APPLAUSE]",
            "...",
        ] {
            let det = QuestionDetector::analyze(raw);
            assert_eq!(
                det.intent,
                IntentKind::Ignore,
                "expected Ignore for {raw:?}"
            );
            assert!(!det.should_answer);
        }
    }

    #[test]
    fn statements_are_stored_as_context_only_without_triggering() {
        let mut ctx = ConversationContextManager::new(ContextConfig::default());
        let decision = ctx.ingest_transcript("Today we are reviewing the database schema.", 1_000);
        assert!(matches!(decision, TranscriptDecision::ContextOnly { .. }));
        assert_eq!(ctx.turn_count(), 1);
    }

    #[test]
    fn deduplicates_normalized_questions_and_applies_debounce() {
        let mut ctx = ConversationContextManager::new(ContextConfig {
            debounce_ms: 1_000,
            dedup_window_ms: 30_000,
            ..ContextConfig::default()
        });

        let d1 = ctx.ingest_transcript("What is RAII?", 1_000);
        assert!(matches!(d1, TranscriptDecision::TriggerAnswer { .. }));

        // Identical normalized question (different casing/punctuation) is deduplicated.
        let d2 = ctx.ingest_transcript("  what is raii  ", 1_400);
        assert!(matches!(d2, TranscriptDecision::DuplicateSuppressed { .. }));

        // Different question arriving within debounce_ms (1000 ms) of last trigger is debounced.
        let d3 = ctx.ingest_transcript("How does borrow checking work?", 1_500);
        assert!(matches!(d3, TranscriptDecision::Debounced { .. }));

        // Different question after debounce_ms triggers cleanly.
        let d4 = ctx.ingest_transcript("How does borrow checking work?", 2_500);
        assert!(matches!(d4, TranscriptDecision::TriggerAnswer { .. }));

        // Cyrillic normalized deduplication
        let d_uk1 = ctx.ingest_transcript("Як працює async у Rust?", 4_000);
        assert!(matches!(d_uk1, TranscriptDecision::TriggerAnswer { .. }));
        let d_uk2 = ctx.ingest_transcript("  як працює async у rust  ", 5_500);
        assert!(matches!(
            d_uk2,
            TranscriptDecision::DuplicateSuppressed { .. }
        ));

        // After clear(), previously deduplicated question can trigger again.
        ctx.clear();
        assert_eq!(ctx.turn_count(), 0);
        let d5 = ctx.ingest_transcript("What is RAII?", 6_000);
        assert!(matches!(d5, TranscriptDecision::TriggerAnswer { .. }));
    }

    #[test]
    fn bounded_context_evicts_by_max_turns_and_max_chars() {
        let mut ctx = ConversationContextManager::new(ContextConfig {
            max_turns: 3,
            max_chars: 100,
            debounce_ms: 0,
            dedup_window_ms: 10_000,
        });

        ctx.record_user_turn("Turn one message", 100, Some("en".into()));
        ctx.record_assistant_reply("Reply one message", 200);
        ctx.record_user_turn("Turn two message", 300, Some("en".into()));
        ctx.record_assistant_reply("Reply two message", 400);

        assert_eq!(ctx.turn_count(), 3, "must enforce max_turns = 3");
        let turns = ctx.turns();
        assert_eq!(turns[0].text, "Reply one message");
        assert_eq!(turns[2].text, "Reply two message");

        // Now enforce max_chars = 100 by adding a long 80-char turn.
        let long_msg = "x".repeat(80);
        ctx.record_user_turn(long_msg.clone(), 500, None);
        assert!(
            ctx.total_chars() <= 100,
            "total_chars {} must not exceed 100",
            ctx.total_chars()
        );
        let msgs = ctx.build_chat_messages();
        assert!(!msgs.is_empty());
        assert_eq!(msgs.last().unwrap().role, ChatRole::User);
    }
}
