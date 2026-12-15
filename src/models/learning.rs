use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::memory::UserMemory;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LearnedExample {
    pub intent: String,
    pub text: String,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LearnedFile {
    version: u32,
    examples: Vec<LearnedExample>,
}

#[derive(Clone, Debug, Default)]
pub struct LearnedStore {
    pub examples: Vec<LearnedExample>,
    path: Option<PathBuf>,
    feedback_path: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FeedbackEntry {
    pub v: u32,
    pub ts: i64,
    pub kind: String,
    pub intent: Option<String>,
    pub user: Option<String>,
    pub hash: Option<String>,
    pub scrubbed: bool,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn learned_path() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("WHYED_LEARNED_PATH") {
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    home_dir().map(|home| home.join(".whyed_learned.json"))
}

fn feedback_path_from(learned: &Option<PathBuf>) -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("WHYED_FEEDBACK_PATH") {
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    learned.as_ref().map(|path| {
        path.parent()
            .map(|parent| parent.join(".whyed_feedback.jsonl"))
            .unwrap_or_else(|| PathBuf::from(".whyed_feedback.jsonl"))
    })
}

pub fn normalize_text(text: &str) -> String {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<&str>>()
        .join(" ")
}

fn fnv_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

const MONTH_WORDS: &[&str] = &[
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

pub fn contains_pii_patterns(text: &str) -> bool {
    let normalized = normalize_text(text);
    if normalized.contains("пароль") || normalized.contains("код доступа") {
        return true;
    }
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
                .replace('ё', "е")
        })
        .filter(|word| !word.is_empty())
        .collect();
    for (index, word) in words.iter().enumerate() {
        if word.contains('@') {
            return true;
        }
        if word.starts_with("http") || word.starts_with("www") {
            return true;
        }
        if word == "пин" || word == "пинкод" {
            return true;
        }
        let digits = word.chars().filter(|c| c.is_ascii_digit()).count();
        if digits >= 7 {
            return true;
        }
        let date_parts: Vec<&str> = word.split('.').collect();
        if date_parts.len() == 3
            && date_parts[0].chars().all(|c| c.is_ascii_digit())
            && date_parts[1].chars().all(|c| c.is_ascii_digit())
            && date_parts[2].chars().all(|c| c.is_ascii_digit())
            && date_parts[0].len() <= 2
            && date_parts[1].len() <= 2
            && date_parts[2].len() >= 2
        {
            return true;
        }
        if (word == "лет" || word == "года" || word == "год")
            && index > 0
            && words[index - 1].chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
        if MONTH_WORDS.contains(&word.as_str()) {
            let prev_digit = index > 0
                && words[index - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && !words[index - 1].is_empty();
            let next_digit = words
                .get(index + 1)
                .map(|next| {
                    !next.is_empty() && next.chars().all(|c| c.is_ascii_digit())
                })
                .unwrap_or(false);
            if prev_digit || next_digit {
                return true;
            }
        }
    }
    false
}

pub fn scrub_candidate(text: &str, memory: &UserMemory) -> Option<String> {
    let collapsed = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    if collapsed.is_empty() || contains_pii_patterns(&collapsed) {
        return None;
    }
    let normalized = format!(" {} ", normalize_text(&collapsed));
    let mut facts: Vec<String> = Vec::new();
    if let Some(value) = &memory.name {
        facts.push(value.clone());
    }
    if let Some(age) = memory.age {
        facts.push(age.to_string());
    }
    if let Some(value) = &memory.location {
        facts.push(value.clone());
        for word in value.split_whitespace() {
            facts.push(word.trim_matches(|c: char| !c.is_alphanumeric()).to_string());
        }
    }
    if let Some(value) = &memory.occupation {
        facts.push(value.clone());
    }
    if let Some(value) = &memory.study {
        facts.push(value.clone());
    }
    if let Some(value) = &memory.birthday {
        facts.push(value.clone());
    }
    for list in [
        &memory.hobbies,
        &memory.likes,
        &memory.dislikes,
        &memory.pets,
        &memory.family,
        &memory.plans,
        &memory.facts,
    ] {
        for value in list {
            facts.push(value.clone());
        }
    }
    for fact in facts {
        let needle = normalize_text(&fact);
        if needle.len() >= 2 && normalized.contains(&format!(" {} ", needle)) {
            return None;
        }
    }
    Some(collapsed)
}

impl LearnedStore {
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn load_default() -> Self {
        match learned_path() {
            Some(path) => Self::load_from(path),
            None => Self::default(),
        }
    }

    pub fn load_from(path: PathBuf) -> Self {
        let feedback_path = feedback_path_from(&Some(path.clone()));
        let mut store = Self {
            examples: Vec::new(),
            path: Some(path.clone()),
            feedback_path,
        };
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(loaded) = serde_json::from_str::<LearnedFile>(&text) {
                if loaded.version == 1 {
                    store.examples = loaded
                        .examples
                        .into_iter()
                        .filter(|entry| {
                            !entry.intent.is_empty()
                                && !entry.text.trim().is_empty()
                                && !contains_pii_patterns(&entry.text)
                        })
                        .collect();
                }
            }
        }
        store
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub fn feedback_path(&self) -> Option<&PathBuf> {
        self.feedback_path.as_ref()
    }

    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let backup = PathBuf::from(format!("{}.bak", path.display()));
        if path.exists() {
            let _ = fs::copy(path, &backup);
        }
        let file = LearnedFile {
            version: 1,
            examples: self.examples.clone(),
        };
        let Ok(text) = serde_json::to_string_pretty(&file) else {
            return;
        };
        let tmp = PathBuf::from(format!("{}.tmp", path.display()));
        if fs::write(&tmp, text).is_err() {
            return;
        }
        let _ = fs::rename(&tmp, path);
    }

    pub fn add(&mut self, intent: &str, text: &str, source: &str) -> bool {
        let normalized = normalize_text(text);
        if normalized.is_empty() || intent.is_empty() {
            return false;
        }
        if self.examples.len() >= 500 {
            return false;
        }
        let same_intent = self
            .examples
            .iter()
            .filter(|entry| entry.intent == intent)
            .count();
        if same_intent >= 30 {
            return false;
        }
        if self
            .examples
            .iter()
            .any(|entry| entry.intent == intent && normalize_text(&entry.text) == normalized)
        {
            return false;
        }
        self.examples.push(LearnedExample {
            intent: intent.to_string(),
            text: text.trim().to_string(),
            added_at: now_unix(),
            source: source.to_string(),
        });
        self.save();
        true
    }

    pub fn clear(&mut self) -> usize {
        let removed = self.examples.len();
        self.examples.clear();
        self.save();
        removed
    }

    pub fn report(&self) -> String {
        if self.examples.is_empty() {
            return "Выученных примеров пока нет. Если мой ответ понравится, напишите /хорошо сразу после него, и я запомню вашу фразу как пример. Сбросить обучение: /learn reset.".to_string();
        }
        let mut lines = vec![format!(
            "Выучено примеров: {}. Последние из них:",
            self.examples.len()
        )];
        for entry in self.examples.iter().rev().take(10) {
            lines.push(format!("• {}: {}", entry.intent, entry.text));
        }
        lines.push("Сбросить всё выученное: /learn reset.".to_string());
        lines.join("\n")
    }

    pub fn append_feedback(
        &self,
        kind: &str,
        intent: Option<&str>,
        user: Option<&str>,
        hash: Option<&str>,
    ) {
        let Some(path) = &self.feedback_path else {
            return;
        };
        let (user_value, hash_value, scrubbed) = match user {
            Some(text) => (Some(text.to_string()), None, true),
            None => (None, hash.map(String::from), false),
        };
        let entry = FeedbackEntry {
            v: 1,
            ts: now_unix(),
            kind: kind.to_string(),
            intent: intent.map(String::from),
            user: user_value,
            hash: hash_value,
            scrubbed,
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut line) = serde_json::to_string(&entry) {
            line.push('\n');
            let _ = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map(|mut handle| {
                    use std::io::Write;
                    let _ = handle.write_all(line.as_bytes());
                });
        }
    }

    pub fn delete_feedback(&self) {
        if let Some(path) = &self.feedback_path {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn hash_text(text: &str) -> String {
    fnv_hash(&normalize_text(text))
}
