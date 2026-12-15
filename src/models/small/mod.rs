use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Duration, Local, Timelike};

use super::data::{intents, Intent};
use super::learning::{
    contains_pii_patterns, hash_text, scrub_candidate, LearnedStore,
};
use super::memory::{MemoryEvent, UserMemory};
use super::web;
use super::wikipedia;

mod calculator;
pub mod context;
pub(crate) mod text;
pub mod wiki_query;

use calculator::evaluate;
use context::ConversationContext;
use text::{
    contains_any, cosine, drop_trailing_question, features, first_matching, is_time_and_date,
    joined_words, split_and, split_clauses, split_sentences, vectorize,
};
use wiki_query::{
    content_tokens, explicit_topic_query, explicit_web_query, explicit_wiki_query, flags_from_text,
    generic_wiki_query, intent_wiki_query, resolve_followup_level, wiki_query_is_marker_only,
    DetailFlags, WikiTopicState,
};

const THRESHOLD: f32 = 0.35;

const MAX_PARTS: usize = 6;

const WEEKDAYS: [&str; 7] = [
    "воскресенье",
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
];

const MONTHS: [&str; 12] = [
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

struct Sample {
    intent: usize,
    vector: HashMap<String, f32>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SessionWiki {
    title: String,
    level: u8,
    expansions: usize,
    covered: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SessionTurn {
    role: String,
    text: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SessionFile {
    turns: usize,
    last_intent: Option<String>,
    last_reply: Option<String>,
    last_wiki: Option<SessionWiki>,
    context_turns: Vec<SessionTurn>,
}

pub struct SmallModel {
    intents: Vec<Intent>,
    idf: HashMap<String, f32>,
    default_idf: f32,
    samples: Vec<Sample>,
    by_name: HashMap<&'static str, usize>,
    last_pick: Vec<usize>,
    rng: u64,
    memory: UserMemory,
    wiki_tried: Vec<String>,
    wiki_full_failed: Vec<String>,
    wiki_articles: HashMap<String, wikipedia::WikiArticle>,
    web_cache: HashMap<String, Vec<web::WebResult>>,
    context: ConversationContext,
    last_wiki: Option<WikiTopicState>,
    topic_is_wiki: bool,
    sentence_flags: Option<DetailFlags>,
    sentence_multi_clause: bool,
    sentence_has_topic: bool,
    last_reply: Option<String>,
    last_intent: Option<usize>,
    turns: usize,
    search_enabled: bool,
    learned: LearnedStore,
    last_input: Option<String>,
    last_reply_intent: Option<usize>,
    kg: super::knowledge::KnowledgeGraph,
    nlg_state: super::knowledge::nlg::NlgState,
    sre_enabled: bool,
    kg_dirty: bool,
    kg_turns_since_prune: usize,
    kg_last_prune_turn: usize,
    kg_last_pruned: usize,
    last_trace: Option<super::knowledge::ReasoningTrace>,
    trace_ring: VecDeque<super::knowledge::ReasoningTrace>,
    last_sre_topic: Option<String>,
    personality: super::personality::PersonalityEngine,
    project_fs: super::fs_ops::ProjectFs,
    pending: Option<PendingAction>,
}

enum Part {
    Text(String),
    Intent(usize),
}

enum SreOutcome {
    Answer(String),
    NoCausal { subject_label: String },
    Skip,
}

#[derive(Clone)]
enum PendingAction {
    FsRemoveFile(String),
    FsRemoveDir(String),
    Sys(super::system::SysAction),
    ShellCurl(String),
}

impl SmallModel {
    fn build_training(
        intents: &[Intent],
        learned_resolved: &[(usize, String)],
    ) -> (Vec<Sample>, HashMap<String, f32>, f32) {
        let mut raw: Vec<(usize, Vec<String>)> = Vec::new();
        let mut document_frequency: HashMap<String, usize> = HashMap::new();

        for (index, intent) in intents.iter().enumerate() {
            for example in intent.examples {
                let list = features(example);
                let mut seen: Vec<&String> = list.iter().collect();
                seen.sort();
                seen.dedup();

                for feature in seen {
                    *document_frequency.entry(feature.clone()).or_insert(0) += 1;
                }

                raw.push((index, list));
            }
        }

        for (index, text) in learned_resolved {
            let list = features(text);
            let mut seen: Vec<&String> = list.iter().collect();
            seen.sort();
            seen.dedup();

            for feature in seen {
                *document_frequency.entry(feature.clone()).or_insert(0) += 1;
            }

            raw.push((*index, list));
        }

        let total = raw.len() as f32;

        let idf: HashMap<String, f32> = document_frequency
            .into_iter()
            .map(|(feature, df)| (feature, ((total + 1.0) / (df as f32 + 1.0)).ln() + 1.0))
            .collect();

        let default_idf = (total + 1.0).ln() + 1.0;

        let samples = raw
            .into_iter()
            .map(|(intent, list)| Sample {
                intent,
                vector: vectorize(list, &idf, default_idf),
            })
            .collect();

        (samples, idf, default_idf)
    }

    pub fn trained() -> Self {
        Self::trained_with_memory_and_learned(
            UserMemory::load_default(),
            LearnedStore::load_default(),
        )
    }

    pub fn trained_with_memory(memory: UserMemory) -> Self {
        Self::trained_with_memory_and_learned(memory, LearnedStore::in_memory())
    }

    pub fn trained_with_memory_and_learned(
        memory: UserMemory,
        learned: LearnedStore,
    ) -> Self {
        let intents = intents();
        let mut by_name = HashMap::new();

        for (index, intent) in intents.iter().enumerate() {
            by_name.insert(intent.name, index);
        }

        let learned_resolved: Vec<(usize, String)> = learned
            .examples
            .iter()
            .filter_map(|entry| {
                let index = *by_name.get(entry.intent.as_str())?;
                if intents[index].examples.is_empty()
                    || entry.text.trim().is_empty()
                    || contains_pii_patterns(&entry.text)
                {
                    return None;
                }
                Some((index, entry.text.clone()))
            })
            .collect();

        let (samples, idf, default_idf) = Self::build_training(&intents, &learned_resolved);

        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(88172645463325252)
            | 1;

        let last_pick = vec![usize::MAX; intents.len()];
        let mut model = Self {
            intents,
            idf,
            default_idf,
            samples,
            by_name,
            last_pick,
            rng: seed,
            memory,
            wiki_tried: Vec::new(),
            wiki_full_failed: Vec::new(),
            wiki_articles: HashMap::new(),
            web_cache: HashMap::new(),
            context: ConversationContext::new(),
            last_wiki: None,
            topic_is_wiki: false,
            sentence_flags: None,
            sentence_multi_clause: false,
            sentence_has_topic: false,
            last_reply: None,
            last_intent: None,
            turns: 0,
            search_enabled: true,
            learned,
            last_input: None,
            last_reply_intent: None,
            kg: super::knowledge::KnowledgeGraph::default(),
            nlg_state: super::knowledge::nlg::NlgState::from_seed(seed ^ 0x9e3779b97f4a7c15),
            sre_enabled: super::knowledge::sre_enabled_from_env(),
            kg_dirty: false,
            kg_turns_since_prune: 0,
            kg_last_prune_turn: 0,
            kg_last_pruned: 0,
            last_trace: None,
            trace_ring: VecDeque::new(),
            last_sre_topic: None,
            personality: super::personality::PersonalityEngine::new(),
            project_fs: super::fs_ops::ProjectFs::from_current_dir(),
            pending: None,
        };
        model.init_knowledge_graph();
        model.load_session();
        model
    }

    fn session_path(&self) -> Option<std::path::PathBuf> {
        self.learned.path().map(|path| {
            path.parent()
                .map(|parent| parent.join(".whyed_session.json"))
                .unwrap_or_else(|| std::path::PathBuf::from(".whyed_session.json"))
        })
    }

    fn load_session(&mut self) {
        let Some(path) = self.session_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(session) = serde_json::from_str::<SessionFile>(&text) else {
            return;
        };
        self.turns = session.turns;
        self.last_reply = session.last_reply;
        if let Some(name) = &session.last_intent {
            if let Some(index) = self.by_name.get(name.as_str()) {
                self.last_intent = Some(*index);
                self.last_reply_intent = Some(*index);
            }
        }
        if let Some(wiki) = session.last_wiki {
            let level = match wiki.level {
                0 => wikipedia::DetailLevel::Brief,
                2 => wikipedia::DetailLevel::Detailed,
                3 => wikipedia::DetailLevel::Maximal,
                _ => wikipedia::DetailLevel::Normal,
            };
            self.last_wiki = Some(WikiTopicState {
                title: wiki.title,
                level,
                expansions: wiki.expansions,
                covered: wiki.covered,
            });
            self.topic_is_wiki = true;
        }
        for turn in session.context_turns {
            self.context.push(&turn.role, &turn.text);
        }
    }

    fn save_session(&self) {
        let Some(path) = self.session_path() else {
            return;
        };
        let session = SessionFile {
            turns: self.turns,
            last_intent: self
                .last_intent
                .map(|index| self.intents[index].name.to_string()),
            last_reply: self.last_reply.clone(),
            last_wiki: self.last_wiki.as_ref().map(|topic| SessionWiki {
                title: topic.title.clone(),
                level: match topic.level {
                    wikipedia::DetailLevel::Brief => 0,
                    wikipedia::DetailLevel::Normal => 1,
                    wikipedia::DetailLevel::Detailed => 2,
                    wikipedia::DetailLevel::Maximal => 3,
                },
                expansions: topic.expansions,
                covered: topic.covered.clone(),
            }),
            context_turns: self
                .context
                .turns()
                .iter()
                .map(|turn| SessionTurn {
                    role: turn.role.clone(),
                    text: turn.text.clone(),
                })
                .collect(),
        };
        if let Ok(text) = serde_json::to_string(&session) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, text);
        }
    }

    fn delete_session_file(&self) {
        if let Some(path) = self.session_path() {
            let _ = std::fs::remove_file(path);
        }
    }

    pub fn set_search_enabled(&mut self, enabled: bool) {
        self.search_enabled = enabled;
    }

    pub fn search_enabled(&self) -> bool {
        self.search_enabled
    }

    pub fn set_sre_enabled(&mut self, enabled: bool) {
        self.sre_enabled = enabled;
    }

    pub fn sre_enabled(&self) -> bool {
        self.sre_enabled
    }

    pub fn knowledge_graph(&self) -> &super::knowledge::KnowledgeGraph {
        &self.kg
    }

    pub fn knowledge_graph_mut(&mut self) -> &mut super::knowledge::KnowledgeGraph {
        &mut self.kg
    }

    fn init_knowledge_graph(&mut self) {
        self.kg = super::knowledge::KnowledgeGraph::load_from_learned(&self.learned);
        if self.kg.is_empty() {
            let intents = self.intents.clone();
            let memory = self.memory.clone();
            self.kg.from_intents(&intents);
            self.kg.from_memory(&memory);
            self.kg_dirty = true;
            self.kg.save();
        }
    }

    pub fn explain_last(&self) -> String {
        match &self.last_trace {
            Some(trace) => super::knowledge::trace::render_trace(trace, &self.kg),
            None => {
                "Пока нечего объяснять: последний ответ я дала обычным способом, без графа знаний."
                    .to_string()
            }
        }
    }

    pub fn graph_report(&self) -> String {
        let file_part = match self.kg.path() {
            Some(path) => match std::fs::metadata(path) {
                Ok(meta) => format!("Файл графа: {} ({} байт).", path.display(), meta.len()),
                Err(_) => format!("Файл графа будет создан: {}.", path.display()),
            },
            None => "Граф пока живёт в памяти (файла нет).".to_string(),
        };
        format!(
            "Граф знаний: {} узлов, {} рёбер. Последний prune: ход {}, удалено рёбер {}. Trace-кольцо: {} записей. {}",
            self.kg.node_count(),
            self.kg.edge_count(),
            self.kg_last_prune_turn,
            self.kg_last_pruned,
            self.trace_ring.len(),
            file_part
        )
    }

    fn apply_trace_feedback(&mut self, positive: bool) {
        if let Some(trace) = self.last_trace.clone() {
            self.kg.apply_feedback_to_trace(&trace, positive);
            self.kg_dirty = true;
        }
    }

    fn apply_personality_marker(
        &mut self,
        answer: String,
        source: &str,
        mode: super::personality::MarkerMode,
        intent_name: Option<&str>,
    ) -> String {
        match self.personality.marker(source, mode, intent_name) {
            Some(marker) if marker.prefix => {
                format!("{} {}", marker.text, answer.trim_start())
            }
            Some(marker) => format!("{} {}", answer.trim_end(), marker.text),
            None => answer,
        }
    }

    pub fn neuro_rust_generate(&mut self, request: &str) -> Option<String> {
        let generated = super::neuro_rust::generate(request)?;
        let findings = super::neuro_rust::scan_dangerous(&generated.code);
        let mut text = format!(
            "Окей, я подготовила для тебя «{}». Вот каркас:\n```rust\n{}\n```\n{}",
            generated.title, generated.code, generated.explanation
        );
        if !findings.is_empty() {
            text.push_str(&format!(
                "\nОбрати внимание: в шаблоне встретились места, требующие осторожности: {}. Перед записью в файл внимательно их проверь.",
                findings.join(", ")
            ));
        }
        Some(text)
    }

    pub fn gen_command(&mut self, args: &str) -> String {
        let trimmed = args.trim();
        let request = match trimmed.split_once(char::is_whitespace) {
            Some((first, rest)) if first.eq_ignore_ascii_case("rust") => rest.trim(),
            _ => trimmed,
        };
        match self.neuro_rust_generate(request) {
            Some(text) => text,
            None => "Не нашла подходящий шаблон под этот запрос. Могу подготовить: сортировку пузырьком, калькулятор CLI, сервер на Axum, HTTP-клиент на reqwest, парсер JSON, змейку на терминале, потоки, связный список, бинарное дерево, бинарный поиск, числа Фибоначчи, стек и простые функции. Напиши, например: /gen rust калькулятор".to_string(),
        }
    }

    pub fn set_project_root(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        self.project_fs = super::fs_ops::ProjectFs::new(path)?;
        Ok(())
    }

    pub fn project_root(&self) -> &std::path::Path {
        self.project_fs.root()
    }

    fn handle_sys_action(&mut self, action: super::system::SysAction) -> String {
        if super::system::requires_confirmation(&action) {
            let question = format!(
                "Подтверди опасное действие: {}? Напиши /yes, чтобы выполнить, /no — чтобы отменить.",
                super::system::describe_action(&action)
            );
            self.pending = Some(PendingAction::Sys(action));
            return question;
        }
        match super::system::run_sys_command(&action, self.project_fs.root()) {
            Ok(out) => out,
            Err(e) => e,
        }
    }

    pub fn sys_command(&mut self, args: &str) -> String {
        match super::system::parse_sys_command(args) {
            Ok(action) => self.handle_sys_action(action),
            Err(e) => e,
        }
    }

    fn ask_remove(&mut self, relative: &str, is_dir: bool) -> String {
        let path = match self.project_fs.resolve(relative) {
            Ok(path) => path,
            Err(e) => return e,
        };
        if !path.exists() {
            return format!("«{}» не существует.", relative);
        }
        if is_dir {
            self.pending = Some(PendingAction::FsRemoveDir(relative.to_string()));
            format!(
                "Подтверди удаление папки {} со всем содержимым? Напиши /yes, чтобы выполнить, /no — чтобы отменить.",
                relative
            )
        } else {
            self.pending = Some(PendingAction::FsRemoveFile(relative.to_string()));
            format!(
                "Подтверди удаление файла {}? Напиши /yes, чтобы выполнить, /no — чтобы отменить.",
                relative
            )
        }
    }

    pub fn fs_command(&mut self, args: &str) -> String {
        let trimmed = args.trim();
        if trimmed.is_empty() {
            return "Файловые команды: /fs ls [папка] — список; /fs read <файл> — прочитать; /fs create <файл> [текст] — создать; /fs write <файл> <текст> — записать; /fs mkdir <папка>; /fs edit <файл> <строка> <текст>; /fs mv <откуда> <куда>; /fs rm <файл> — удалить (с подтверждением); /fs rmdir <папка> — удалить папку (с подтверждением); /fs search <маска> — найти файлы. Всё строго внутри папки проекта.".to_string();
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let verb = parts.next().unwrap_or("").to_lowercase();
        let rest = parts.next().unwrap_or("").trim();
        let first_arg = || rest.split_whitespace().next().unwrap_or("").to_string();
        let result = match verb.as_str() {
            "ls" | "list" | "список" => {
                let path = if first_arg().is_empty() { ".".to_string() } else { first_arg() };
                self.project_fs.list_dir(&path)
            }
            "read" | "cat" | "покажи" | "прочитай" => {
                if first_arg().is_empty() {
                    Err("Укажи файл: /fs read <файл>.".to_string())
                } else {
                    self.project_fs.read_file(&first_arg())
                }
            }
            "create" | "создай" => {
                if first_arg().is_empty() {
                    Err("Укажи файл: /fs create <файл> [текст].".to_string())
                } else {
                    let path = first_arg();
                    let content = rest[path.len()..].trim();
                    self.project_fs.create_file(&path, content)
                }
            }
            "write" | "запиши" | "сохрани" => {
                if first_arg().is_empty() {
                    Err("Укажи файл и текст: /fs write <файл> <текст>.".to_string())
                } else {
                    let path = first_arg();
                    let content = rest[path.len()..].trim();
                    self.project_fs.write_file(&path, content)
                }
            }
            "mkdir" | "папка" => {
                if first_arg().is_empty() {
                    Err("Укажи папку: /fs mkdir <папка>.".to_string())
                } else {
                    self.project_fs.mkdir(&first_arg())
                }
            }
            "edit" | "измени" => {
                let mut tokens = rest.splitn(3, char::is_whitespace);
                let path = tokens.next().unwrap_or("").to_string();
                let line_raw = tokens.next().unwrap_or("");
                let text = tokens.next().unwrap_or("").trim();
                match line_raw.parse::<usize>() {
                    Ok(line) if !path.is_empty() && !text.is_empty() => {
                        self.project_fs.edit_line(&path, line, text)
                    }
                    _ => Err("Нужно: /fs edit <файл> <номер строки> <новый текст>.".to_string()),
                }
            }
            "mv" | "rename" | "переименуй" | "перемести" => {
                let mut tokens = rest.split_whitespace();
                let from = tokens.next().unwrap_or("").to_string();
                let to = tokens.next().unwrap_or("").to_string();
                if from.is_empty() || to.is_empty() {
                    Err("Нужно: /fs mv <откуда> <куда>.".to_string())
                } else {
                    self.project_fs.rename_or_move(&from, &to)
                }
            }
            "rm" | "удали" => {
                if first_arg().is_empty() {
                    return "Укажи файл: /fs rm <файл>.".to_string();
                }
                return match self.project_fs.resolve(&first_arg()) {
                    Ok(path) if path.is_dir() => {
                        self.ask_remove(&first_arg(), true)
                    }
                    Ok(_) => self.ask_remove(&first_arg(), false),
                    Err(e) => e,
                };
            }
            "rmdir" => {
                if first_arg().is_empty() {
                    return "Укажи папку: /fs rmdir <папка>.".to_string();
                }
                return self.ask_remove(&first_arg(), true);
            }
            "search" | "найди" | "поиск" => {
                if rest.is_empty() {
                    Err("Укажи, что искать: /fs search <часть имени>.".to_string())
                } else {
                    let found = self.project_fs.search_by_name(rest);
                    if found.is_empty() {
                        Ok(format!("В папке проекта ничего не нашла по запросу «{}».", rest))
                    } else {
                        Ok(format!(
                            "Нашла в проекте:\n{}",
                            found
                                .iter()
                                .map(|name| format!("• {}", name))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ))
                    }
                }
            }
            _ => Err("Не поняла файловую команду. Попробуй /fs ls или /fs help — список команд выше по /fs без аргументов.".to_string()),
        };
        match result {
            Ok(text) => text,
            Err(e) => e,
        }
    }

    pub fn shell_command(&mut self, args: &str) -> String {
        match super::shell::parse_shell_command(args) {
            Ok(parsed) => {
                if parsed.needs_confirmation {
                    let url = match &parsed.command {
                        super::shell::SafeCommand::CurlFetch(url) => url.clone(),
                        _ => String::new(),
                    };
                    self.pending = Some(PendingAction::ShellCurl(url));
                    format!(
                        "Подтверди сетевой запрос: {}? Напиши /yes, чтобы выполнить, /no — чтобы отменить.",
                        parsed.description
                    )
                } else {
                    match super::shell::execute_shell(&self.project_fs, &parsed) {
                        Ok(text) => text,
                        Err(e) => e,
                    }
                }
            }
            Err(e) => e,
        }
    }

    pub fn confirm_pending(&mut self) -> String {
        let Some(pending) = self.pending.take() else {
            return "Нет ожидающих действий. Сначала попроси меня сделать что-то опасное, например: удали файл notes.txt.".to_string();
        };
        match pending {
            PendingAction::FsRemoveFile(path) => match self.project_fs.remove_file(&path) {
                Ok(text) => text,
                Err(e) => e,
            },
            PendingAction::FsRemoveDir(path) => match self.project_fs.remove_dir(&path) {
                Ok(text) => text,
                Err(e) => e,
            },
            PendingAction::Sys(action) => {
                match super::system::run_sys_command(&action, self.project_fs.root()) {
                    Ok(out) => out,
                    Err(e) => e,
                }
            }
            PendingAction::ShellCurl(url) => match super::shell::fetch_url(&url) {
                Ok(text) => text,
                Err(e) => e,
            },
        }
    }

    pub fn cancel_pending(&mut self) -> String {
        if self.pending.take().is_some() {
            "Отменила. Ничего не выполнила.".to_string()
        } else {
            "Нет ожидающих действий — отменять нечего.".to_string()
        }
    }

    fn natural_code_action(&mut self, joined: &str, piece: &str) -> Option<String> {
        if let Some(action) = super::system::natural_sys_action(joined) {
            return Some(self.handle_sys_action(action));
        }
        let lowered = piece.to_lowercase().replace('ё', "е");
        let after = |prefix: &str| -> Option<String> {
            lowered
                .strip_prefix(prefix)
                .map(|rest| rest.trim().to_string())
        };
        if let Some(rest) = after("создай файл ") {
            let mut tokens = rest.splitn(2, char::is_whitespace);
            let path = tokens.next().unwrap_or("").to_string();
            if path.is_empty() {
                return None;
            }
            let mut content = tokens.next().unwrap_or("").trim().to_string();
            if let Some(stripped) = content.strip_prefix("с содержимым ") {
                content = stripped.trim().to_string();
            }
            return Some(match self.project_fs.create_file(&path, &content) {
                Ok(text) => text,
                Err(e) => e,
            });
        }
        if let Some(rest) = after("создай папку ") {
            let path = rest.split_whitespace().next().unwrap_or("").to_string();
            if path.is_empty() {
                return None;
            }
            return Some(match self.project_fs.mkdir(&path) {
                Ok(text) => text,
                Err(e) => e,
            });
        }
        if let Some(rest) = after("удали файл ") {
            let path = rest.split_whitespace().next().unwrap_or("").to_string();
            if path.is_empty() {
                return None;
            }
            return Some(self.ask_remove(&path, false));
        }
        if let Some(rest) = after("удали папку ") {
            let path = rest.split_whitespace().next().unwrap_or("").to_string();
            if path.is_empty() {
                return None;
            }
            return Some(self.ask_remove(&path, true));
        }
        for prefix in ["покажи файл ", "прочитай файл ", "открой файл "] {
            if let Some(rest) = after(prefix) {
                let path = rest.split_whitespace().next().unwrap_or("").to_string();
                if path.is_empty() {
                    return None;
                }
                return Some(match self.project_fs.read_file(&path) {
                    Ok(text) => text,
                    Err(e) => e,
                });
            }
        }
        if lowered == "список файлов" || lowered == "перечисли файлы" {
            return Some(match self.project_fs.list_dir(".") {
                Ok(text) => text,
                Err(e) => e,
            });
        }
        for prefix in ["покажи файлы в ", "список файлов в ", "перечисли файлы в "] {
            if let Some(rest) = after(prefix) {
                let path = rest.split_whitespace().next().unwrap_or("").to_string();
                if path.is_empty() {
                    return None;
                }
                return Some(match self.project_fs.list_dir(&path) {
                    Ok(text) => text,
                    Err(e) => e,
                });
            }
        }
        if let Some(rest) = after("найди файл ") {
            if rest.is_empty() || rest.contains("вики") || rest.contains("интернет") {
                return None;
            }
            let found = self.project_fs.search_by_name(&rest);
            return Some(if found.is_empty() {
                format!("В папке проекта ничего не нашла по запросу «{}».", rest)
            } else {
                format!(
                    "Нашла в проекте:\n{}",
                    found
                        .iter()
                        .map(|name| format!("• {}", name))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            });
        }
        for prefix in ["выполни команду ", "выполни ", "запусти команду "] {
            if let Some(rest) = after(prefix) {
                let first = rest.split_whitespace().next().unwrap_or("");
                if matches!(
                    first,
                    "ls" | "cat" | "echo" | "grep" | "pwd" | "whoami" | "ipconfig" | "ping"
                        | "curl" | "wget"
                ) {
                    return Some(self.shell_command(&rest));
                }
                return None;
            }
        }
        None
    }

    fn trace_protected_ids(
        &self,
    ) -> (HashSet<super::knowledge::NodeId>, HashSet<super::knowledge::EdgeId>) {
        let mut nodes: HashSet<super::knowledge::NodeId> = HashSet::new();
        let mut edges: HashSet<super::knowledge::EdgeId> = HashSet::new();
        let collect = |trace: &super::knowledge::ReasoningTrace,
                           nodes: &mut HashSet<super::knowledge::NodeId>,
                           edges: &mut HashSet<super::knowledge::EdgeId>| {
            for id in trace.path.iter().chain(trace.used_nodes.iter()) {
                nodes.insert(*id);
            }
            for step in &trace.steps {
                if let Some(edge) = step.edge {
                    edges.insert(edge);
                }
                if let Some(node) = step.node {
                    nodes.insert(node);
                }
            }
        };
        if let Some(trace) = &self.last_trace {
            collect(trace, &mut nodes, &mut edges);
        }
        for trace in self.trace_ring.iter() {
            collect(trace, &mut nodes, &mut edges);
        }
        (nodes, edges)
    }

    pub fn user_name(&self) -> Option<String> {
        self.memory.name.clone()
    }

    pub fn memory_report(&self) -> String {
        self.memory.report()
    }

    pub fn forget_all(&mut self) -> String {
        self.memory.clear();
        self.memory.save();
        self.delete_session_file();
        self.reset_learning();
        self.learned.delete_feedback();
        self.kg.rebuild_from_memory(&UserMemory::default());
        self.last_trace = None;
        self.last_sre_topic = None;
        self.trace_ring.clear();
        self.kg_dirty = true;
        self.kg.save();
        let text = self.pick_named("memory_forget_all");
        self.fill(text)
    }

    pub fn reset_learning(&mut self) -> usize {
        let removed = self.learned.clear();
        let (samples, idf, default_idf) = Self::build_training(&self.intents, &[]);
        self.samples = samples;
        self.idf = idf;
        self.default_idf = default_idf;
        self.kg.reset_learned_support();
        self.kg_dirty = true;
        removed
    }

    pub fn learning_report(&self) -> String {
        let mut report = self.learned.report();
        let total = self.kg.learned_support_total();
        if total > 0 {
            report.push_str(&format!(
                "\nПоддержка тем по вашим оценкам «хорошо»: {} (только счётчики, без фраз).",
                total
            ));
        }
        report
    }

    pub fn rate_last(&mut self, positive: bool) -> String {
        let Some(input) = self.last_input.take() else {
            return "Сначала напишите мне что-нибудь, а потом оцените ответ командой /хорошо или /плохо.".to_string();
        };
        let Some(intent_index) = self.last_reply_intent else {
            let kind = if positive { "good" } else { "bad" };
            self.learned.append_feedback(kind, None, None, Some(&hash_text(&input)));
            self.apply_trace_feedback(positive);
            return "Этот ответ не из обычной темы, поэтому учиться на нём не стану. Но спасибо за оценку!".to_string();
        };
        let intent_name = self.intents[intent_index].name;
        if !positive {
            self.learned
                .append_feedback("bad", Some(intent_name), None, Some(&hash_text(&input)));
            self.apply_trace_feedback(false);
            return "Поняла, буду внимательнее. Отметку сохранила, а учиться на этой фразе не стану.".to_string();
        }
        match scrub_candidate(&input, &self.memory) {
            None => {
                self.learned.append_feedback(
                    "good_rejected",
                    Some(intent_name),
                    None,
                    Some(&hash_text(&input)),
                );
                self.apply_trace_feedback(true);
                "Спасибо! Но учиться на этой фразе не стану: в ней могут быть личные данные.".to_string()
            }
            Some(clean) => {
                if self.learned.add(intent_name, &clean, "feedback") {
                    let vector = vectorize(
                        features(&clean),
                        &self.idf,
                        self.default_idf,
                    );
                    self.samples.push(Sample {
                        intent: intent_index,
                        vector,
                    });
                    self.learned
                        .append_feedback("good", Some(intent_name), Some(&clean), None);
                    self.kg.note_learned_example(intent_name);
                    self.apply_trace_feedback(true);
                    "Спасибо! Запомнила эту фразу как пример и впредь буду отвечать точнее.".to_string()
                } else {
                    self.learned
                        .append_feedback("good", Some(intent_name), Some(&clean), None);
                    self.apply_trace_feedback(true);
                    "Спасибо! Эта фраза у меня уже есть как пример, дублировать не стала.".to_string()
                }
            }
        }
    }

    pub fn forget_one(&mut self, arg: &str) -> String {
        let removed = self.memory.forget_matching(arg);
        self.memory.save();
        {
            let mem = self.memory.clone();
            self.kg.rebuild_from_memory(&mem);
        }
        self.last_trace = None;
        self.last_sre_topic = None;
        self.trace_ring.clear();
        self.kg_dirty = true;
        self.kg.save();
        if removed.is_empty() {
            let text = self.pick_named("memory_forget_not_found");
            self.fill(text)
        } else {
            let text = self
                .pick_named("memory_forgot")
                .replace("{value}", &removed.join(", "));
            self.fill(&text)
        }
    }

    pub fn wiki_need_query(&mut self) -> String {
        let text = self.pick_named("wikipedia");
        self.fill(text)
    }

    pub fn wiki_search(&mut self, query: &str) -> String {
        let query = query.trim();
        if !self.search_enabled {
            return self.wiki_need_query();
        }
        if query.is_empty() {
            return self.wiki_need_query();
        }
        let flags = flags_from_text(query);
        let topic = explicit_topic_query(query).unwrap_or_else(|| {
            let content = wiki_query::content_tokens(query);
            if content.is_empty() {
                query.to_string()
            } else {
                content.join(" ")
            }
        });
        if topic.trim().is_empty() {
            return self.wiki_need_query();
        }
        let request = wikipedia::WikiRequest {
            level: flags.level_hint.unwrap_or(wikipedia::DetailLevel::Normal),
            aspect: flags.aspect,
            simple: flags.simple,
            stepwise: flags.stepwise,
            style: flags.style,
        };
        self.wiki_answer_with(&topic, true, &request, false)
            .unwrap_or_else(|| self.wiki_need_query())
    }

    pub fn web_need_query(&mut self) -> String {
        let text = self.pick_named("web_need_query");
        self.fill(text)
    }

    pub fn web_search(&mut self, query: &str) -> String {
        let query = query.trim();
        if !self.search_enabled {
            return self.web_need_query();
        }
        if query.is_empty() {
            return self.web_need_query();
        }
        let topic = match explicit_web_query(query) {
            Some(found) if !found.trim().is_empty() => found,
            Some(_) => return self.web_need_query(),
            None => query.to_string(),
        };
        self.web_answer(&topic, true)
            .unwrap_or_else(|| self.web_need_query())
    }

    fn format_web_results(&mut self, results: &[web::WebResult], query: &str) -> String {
        let lines: Vec<String> = results
            .iter()
            .enumerate()
            .map(|(i, result)| {
                if result.snippet.is_empty() {
                    format!("{}. {}\n   {}", i + 1, result.title, result.url)
                } else {
                    format!(
                        "{}. {}\n   {}\n   {}",
                        i + 1,
                        result.title,
                        result.snippet,
                        result.url
                    )
                }
            })
            .collect();
        let template = self.pick_named("web_found");
        let filled = self.fill(template);
        filled
            .replace("{results}", &lines.join("\n"))
            .replace("{query}", query)
    }

    fn web_results_answer(&mut self, query: &str) -> Result<Option<String>, ()> {
        if !self.search_enabled {
            return Ok(None);
        }
        let normalized = joined_words(query);
        if let Some(results) = self.web_cache.get(&normalized).cloned() {
            return Ok(Some(self.format_web_results(&results, query)));
        }
        match web::search(query) {
            Ok(Some(results)) => {
                self.web_cache.insert(normalized, results.clone());
                Ok(Some(self.format_web_results(&results, query)))
            }
            Ok(None) => Ok(None),
            Err(_) => Err(()),
        }
    }

    fn web_answer(&mut self, query: &str, explicit: bool) -> Option<String> {
        match self.web_results_answer(query) {
            Ok(Some(answer)) => Some(answer),
            Ok(None) => {
                if explicit {
                    let template = self.pick_named("web_not_found");
                    let filled = self.fill(template);
                    Some(filled.replace("{query}", query))
                } else {
                    None
                }
            }
            Err(_) => {
                if explicit {
                    let template = self.pick_named("web_unavailable");
                    let filled = self.fill(template);
                    Some(filled.replace("{query}", query))
                } else {
                    None
                }
            }
        }
    }

    fn context_need_topic_answer(&mut self) -> String {
        let text = self.pick_named("context_need_topic");
        self.fill(text)
    }

    fn effective_flags(&self, piece: &str) -> DetailFlags {
        let local = flags_from_text(piece);
        let Some(sentence) = self.sentence_flags else {
            return local;
        };
        DetailFlags {
            level_hint: local.level_hint.or(sentence.level_hint),
            aspect: if local.aspect != wikipedia::WikiAspect::General {
                local.aspect
            } else {
                sentence.aspect
            },
            simple: local.simple || sentence.simple,
            stepwise: local.stepwise || sentence.stepwise,
            expansion: local.expansion || sentence.expansion,
            explain: local.explain || sentence.explain,
            style: if local.style != wikipedia::WikiStyle::Neutral {
                local.style
            } else {
                sentence.style
            },
        }
    }

    fn format_wiki_found(
        &mut self,
        summary: &wikipedia::WikiSummary,
        query: &str,
        request: &wikipedia::WikiRequest,
        is_followup: bool,
    ) -> String {
        let intent = if request.stepwise {
            "wiki_step_found"
        } else if request.style == wikipedia::WikiStyle::Child {
            "wiki_child_found"
        } else if request.style == wikipedia::WikiStyle::Academic {
            "wiki_academic_found"
        } else if request.style == wikipedia::WikiStyle::Humorous {
            "wiki_fun_found"
        } else if request.style == wikipedia::WikiStyle::Slang {
            "wiki_slang_found"
        } else if request.style == wikipedia::WikiStyle::Conversational {
            "wiki_chat_found"
        } else if request.simple {
            "wiki_simple_found"
        } else if is_followup {
            "wiki_more_found"
        } else if request.level >= wikipedia::DetailLevel::Detailed {
            "wiki_detailed_found"
        } else {
            "wiki_found"
        };
        let template = self.pick_named(intent);
        let filled = self.fill(template);
        filled
            .replace("{title}", &summary.title)
            .replace("{summary}", &summary.summary)
            .replace("{url}", &summary.url)
            .replace("{query}", query)
    }

    fn wiki_answer_with(
        &mut self,
        query: &str,
        explicit: bool,
        request: &wikipedia::WikiRequest,
        is_followup: bool,
    ) -> Option<String> {
        let effective_query = match &self.last_wiki {
            Some(topic) => {
                let query_stem = wikipedia::text::consonant_stem(query);
                let title_stem = wikipedia::text::consonant_stem(&topic.title);
                if query_stem.chars().count() >= 3 && query_stem == title_stem {
                    topic.title.clone()
                } else {
                    query.to_string()
                }
            }
            None => query.to_string(),
        };
        let normalized = joined_words(&effective_query);
        if !explicit && self.wiki_tried.contains(&normalized) {
            return None;
        }
        if !self.wiki_tried.contains(&normalized) {
            self.wiki_tried.push(normalized.clone());
        }

        let mut article = self.wiki_articles.get(&normalized).cloned();
        if article.is_none() {
            if let Some(topic) = &self.last_wiki {
                if joined_words(query) == joined_words(&topic.title) {
                    article = self.wiki_articles.get(&joined_words(&topic.title)).cloned();
                }
            }
        }
        if article.is_none() {
            article = wikipedia::cached_intro_article(&effective_query)
                .or_else(|| wikipedia::cached_intro_article(query));
        }
        if article.is_none() && !self.search_enabled {
            return None;
        }
        if article.is_none() {
            match wikipedia::fetch_intro(&effective_query) {
                Ok(Some(found)) => {
                    article = Some(found);
                }
                Ok(None) => {
                    if explicit {
                        if let Ok(Some(answer)) = self.web_results_answer(query) {
                            return Some(answer);
                        }
                        let template = self.pick_named("wiki_not_found");
                        let filled = self.fill(template);
                        return Some(filled.replace("{query}", query));
                    }
                    return None;
                }
                Err(_) => {
                    if explicit {
                        if let Ok(Some(answer)) = self.web_results_answer(query) {
                            return Some(answer);
                        }
                        let template = self.pick_named("wiki_unavailable");
                        let filled = self.fill(template);
                        return Some(filled.replace("{query}", query));
                    }
                    return None;
                }
            }
        }

        let mut article = article.unwrap();
        let previous = self.last_wiki.clone();
        let same_title = previous
            .as_ref()
            .map(|topic| topic.title == article.title)
            .unwrap_or(false);
        let restyle_only = same_title
            && is_followup
            && request.aspect == wikipedia::WikiAspect::General
            && !request.simple
            && !request.stepwise
            && request.style != wikipedia::WikiStyle::Neutral
            && previous
                .as_ref()
                .map(|topic| request.level == topic.level)
                .unwrap_or(false);
        let reuse = same_title
            && !restyle_only
            && (is_followup
                || request.aspect != wikipedia::WikiAspect::General
                || previous
                    .as_ref()
                    .map(|topic| request.level > topic.level)
                    .unwrap_or(false));
        let covered = if reuse {
            previous.as_ref().unwrap().covered.clone()
        } else {
            Vec::new()
        };
        let expansions = if reuse {
            previous.as_ref().unwrap().expansions + if is_followup { 1 } else { 0 }
        } else {
            0
        };

        let needs_full = request.level >= wikipedia::DetailLevel::Detailed
            || request.aspect != wikipedia::WikiAspect::General
            || request.simple
            || request.stepwise
            || request.style != wikipedia::WikiStyle::Neutral;
        if self.search_enabled
            && needs_full
            && article.sections.len() <= 1
            && !self.wiki_full_failed.contains(&article.title)
        {
            match wikipedia::fetch_full(&article.title) {
                Ok(Some(full)) => {
                    article = full;
                }
                _ => {
                    self.wiki_full_failed.push(article.title.clone());
                }
            }
        }

        self.wiki_articles.insert(normalized, article.clone());
        self.wiki_articles
            .insert(joined_words(&article.title), article.clone());

        let composed = match wikipedia::compose_summary(&article, request, expansions, &covered)
        {
            Ok(summary) => Ok(summary),
            Err(wikipedia::WikiMiss::Insufficient)
                if request.aspect == wikipedia::WikiAspect::General
                    && matches!(
                        request.style,
                        wikipedia::WikiStyle::Conversational
                            | wikipedia::WikiStyle::Humorous
                            | wikipedia::WikiStyle::Slang
                    ) =>
            {
                let general_request = wikipedia::WikiRequest {
                    aspect: wikipedia::WikiAspect::General,
                    style: wikipedia::WikiStyle::Neutral,
                    ..*request
                };
                match wikipedia::compose_summary(
                    &article,
                    &general_request,
                    expansions,
                    &covered,
                ) {
                    Ok(summary) => Ok(summary),
                    Err(wikipedia::WikiMiss::NoMore) => Err(wikipedia::WikiMiss::NoMore),
                    Err(_) => Err(wikipedia::WikiMiss::Insufficient),
                }
            }
            Err(error) => Err(error),
        };

        match composed {
            Ok(summary) => {
                let mut new_covered = covered.clone();
                for sentence in &summary.selected {
                    let value = joined_words(sentence);
                    if !new_covered.contains(&value) {
                        new_covered.push(value);
                    }
                }
                self.last_wiki = Some(WikiTopicState {
                    title: summary.title.clone(),
                    level: request.level,
                    expansions,
                    covered: new_covered,
                });
                self.topic_is_wiki = true;
                if self.sre_enabled {
                    let report = self.kg.ingest_wiki_article(&article, &summary.selected);
                    if !report.inserted_edges.is_empty() {
                        self.kg_dirty = true;
                    }
                }
                Some(self.format_wiki_found(&summary, query, request, is_followup))
            }
            Err(wikipedia::WikiMiss::Insufficient) => {
                self.last_wiki = Some(WikiTopicState {
                    title: article.title.clone(),
                    level: request.level,
                    expansions,
                    covered,
                });
                self.topic_is_wiki = true;
                let template = self.pick_named("wiki_insufficient");
                let filled = self.fill(template);
                Some(
                    filled
                        .replace("{title}", &article.title)
                        .replace("{query}", query)
                        .replace("{url}", &article.url),
                )
            }
            Err(wikipedia::WikiMiss::NoMore) => {
                self.last_wiki = Some(WikiTopicState {
                    title: article.title.clone(),
                    level: request.level,
                    expansions,
                    covered,
                });
                self.topic_is_wiki = true;
                let template = self.pick_named("wiki_no_more");
                let filled = self.fill(template);
                Some(
                    filled
                        .replace("{title}", &article.title)
                        .replace("{query}", query)
                        .replace("{url}", &article.url),
                )
            }
        }
    }

    fn follow_up_answer(&mut self, piece: &str, flags: &DetailFlags) -> Option<String> {
        if !content_tokens(piece).is_empty() {
            return None;
        }

        let wiki_title = self.last_wiki.as_ref().map(|topic| topic.title.clone());
        let wiki_level = self.last_wiki.as_ref().map(|topic| topic.level);

        if let Some(title) = wiki_title.clone() {
            if self.topic_is_wiki
                || flags.expansion
                || flags.level_hint.is_some()
                || flags.aspect != wikipedia::WikiAspect::General
                || flags.simple
                || flags.stepwise
                || flags.style != wikipedia::WikiStyle::Neutral
            {
                let request = wikipedia::WikiRequest {
                    level: resolve_followup_level(flags, wiki_level),
                    aspect: flags.aspect,
                    simple: flags.simple,
                    stepwise: flags.stepwise,
                    style: flags.style,
                };
                if let Some(answer) = self.wiki_answer_with(&title, true, &request, true) {
                    return Some(answer);
                }
            }
        }

        if !self.topic_is_wiki {
            if let Some(topic) = self.last_sre_topic.clone() {
                if flags.expansion
                    || flags.level_hint.is_some()
                    || flags.aspect != wikipedia::WikiAspect::General
                    || flags.simple
                    || flags.stepwise
                    || flags.explain
                    || flags.style != wikipedia::WikiStyle::Neutral
                {
                    let request = wikipedia::WikiRequest {
                        level: resolve_followup_level(flags, None),
                        aspect: flags.aspect,
                        simple: flags.simple,
                        stepwise: flags.stepwise,
                        style: flags.style,
                    };
                    if let Some(answer) = self.wiki_answer_with(&topic, true, &request, true) {
                        return Some(answer);
                    }
                    return Some(format!(
                        "Тема «{}» у меня есть, но без сохранённой статьи и включённого поиска я не могу рассказать о ней подробнее.",
                        topic
                    ));
                }
            }
        }

        if let Some(intent_index) = self.last_intent {
            let intent_name = self.intents[intent_index].name;
            if let Some(query) = intent_wiki_query(intent_name) {
                let request = wikipedia::WikiRequest {
                    level: resolve_followup_level(flags, None),
                    aspect: flags.aspect,
                    simple: flags.simple,
                    stepwise: flags.stepwise,
                    style: flags.style,
                };
                if let Some(answer) = self.wiki_answer_with(query, false, &request, false) {
                    return Some(answer);
                }
            }
            self.topic_is_wiki = false;
            let answer = self.compose(intent_index);
            return Some(answer);
        }

        if let Some(title) = wiki_title {
            let request = wikipedia::WikiRequest {
                level: resolve_followup_level(flags, wiki_level),
                aspect: flags.aspect,
                simple: flags.simple,
                stepwise: flags.stepwise,
                style: flags.style,
            };
            if let Some(answer) = self.wiki_answer_with(&title, true, &request, true) {
                return Some(answer);
            }
        }

        Some(self.context_need_topic_answer())
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn pick(&mut self, index: usize) -> &'static str {
        let responses = self.intents[index].responses;

        if responses.len() <= 1 {
            return responses.first().copied().unwrap_or("");
        }

        let mut choice = (self.next_rand() as usize) % responses.len();

        if choice == self.last_pick[index] {
            choice = (choice + 1) % responses.len();
        }

        self.last_pick[index] = choice;
        responses[choice]
    }

    fn pick_named(&mut self, name: &str) -> &'static str {
        match self.by_name.get(name).copied() {
            Some(index) => self.pick(index),
            None => "",
        }
    }

    fn fill(&mut self, text: &str) -> String {
        let mut out = text.to_string();

        if out.contains("{name}") {
            out = match self.memory.name.clone() {
                Some(name) => out.replace("{name}", &name),
                None => out
                    .replace(", {name}", "")
                    .replace("{name}, ", "")
                    .replace(" {name}", "")
                    .replace("{name}", ""),
            };
        }

        if out.contains("{age}") {
            let age = self.memory.age.map(|a| a.to_string()).unwrap_or_default();
            out = out.replace("{age}", &age);
        }

        if out.contains("{location}") {
            let value = self.memory.location.clone().unwrap_or_default();
            out = out.replace("{location}", &value);
        }
        if out.contains("{occupation}") {
            let value = self.memory.occupation.clone().unwrap_or_default();
            out = out.replace("{occupation}", &value);
        }
        if out.contains("{study}") {
            let value = self.memory.study.clone().unwrap_or_default();
            out = out.replace("{study}", &value);
        }
        if out.contains("{birthday}") {
            let value = self.memory.birthday.clone().unwrap_or_default();
            out = out.replace("{birthday}", &value);
        }
        if out.contains("{likes}") {
            let value = self.memory.likes_text();
            out = out.replace("{likes}", &value);
        }
        if out.contains("{dislikes}") {
            let value = self.memory.dislikes_text();
            out = out.replace("{dislikes}", &value);
        }
        if out.contains("{hobbies}") {
            let value = self.memory.hobbies_text();
            out = out.replace("{hobbies}", &value);
        }
        if out.contains("{hobby}") {
            let value = self.memory.hobbies_text();
            out = out.replace("{hobby}", &value);
        }
        if out.contains("{pets}") {
            let value = self.memory.pets_text();
            out = out.replace("{pets}", &value);
        }
        if out.contains("{family}") {
            let value = self.memory.family_text();
            out = out.replace("{family}", &value);
        }
        if out.contains("{plans}") {
            let value = self.memory.plans_text();
            out = out.replace("{plans}", &value);
        }
        if out.contains("{facts}") {
            let value = self.memory.facts_text();
            out = out.replace("{facts}", &value);
        }
        if out.contains("{about}") {
            let value = self.memory.about_text();
            out = out.replace("{about}", &value);
        }
        if out.contains("{version}") {
            out = out.replace("{version}", env!("CARGO_PKG_VERSION"));
        }

        if out.contains("{time}") || out.contains("{date}") || out.contains("{weekday}") {
            let now = Local::now();
            let weekday = now.weekday().num_days_from_sunday() as usize;
            let month = now.month() as usize;

            out = out
                .replace("{time}", &format!("{:02}:{:02}", now.hour(), now.minute()))
                .replace("{weekday}", WEEKDAYS[weekday])
                .replace(
                    "{date}",
                    &format!("{} {} {} года", now.day(), MONTHS[month - 1], now.year()),
                );
        }

        if out.contains("{coin}") {
            let side = if self.next_rand().is_multiple_of(2) {
                "Орёл"
            } else {
                "Решка"
            };
            out = out.replace("{coin}", side);
        }

        if out.contains("{dice}") {
            let value = self.next_rand() % 6 + 1;
            out = out.replace("{dice}", &value.to_string());
        }

        if out.contains("{turns}") {
            let turns_word = if (11..=14).contains(&(self.turns % 100)) {
                "сообщений"
            } else {
                match self.turns % 10 {
                    1 => "сообщение",
                    2..=4 => "сообщения",
                    _ => "сообщений",
                }
            };
            out = out.replace("{turns}", &format!("{} {}", self.turns, turns_word));
        }

        out
    }

    fn fill_event(&mut self, text: &str, event: &MemoryEvent) -> String {
        let prepared = text
            .replace("{value}", &event.value)
            .replace("{old}", event.previous.as_deref().unwrap_or(""));
        self.fill(&prepared)
    }

    fn classify_scored(&self, input: &str) -> (Option<usize>, f32) {
        let query = vectorize(features(input), &self.idf, self.default_idf);

        if query.is_empty() {
            return (None, 0.0);
        }

        let mut best_intent = None;
        let mut best_score = 0.0f32;

        for sample in &self.samples {
            let score = cosine(&query, &sample.vector);

            if score > best_score {
                best_score = score;
                best_intent = Some(sample.intent);
            }
        }

        (best_intent, best_score)
    }

    pub fn predicted_intent(&self, input: &str) -> Option<(&'static str, f32)> {
        let (intent, score) = self.classify_scored(input);
        if score < THRESHOLD {
            return None;
        }
        intent.map(|index| (self.intents[index].name, score))
    }

    pub fn classify_all(&self, input: &str) -> Vec<(&'static str, f32)> {
        let query = vectorize(features(input), &self.idf, self.default_idf);
        let mut best: HashMap<usize, f32> = HashMap::new();
        for sample in &self.samples {
            let score = cosine(&query, &sample.vector);
            let entry = best.entry(sample.intent).or_insert(0.0);
            if score > *entry {
                *entry = score;
            }
        }
        let mut ranked: Vec<(usize, f32)> = best.into_iter().collect();
        ranked.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        ranked
            .into_iter()
            .map(|(index, score)| (self.intents[index].name, score))
            .collect()
    }

    fn mirror_target(&self) -> Option<&'static str> {
        let last = self.last_intent?;

        match self.intents[last].name {
            "how_are_you" | "fine" | "meh" | "sad" | "happy" | "tired" => Some("how_are_you"),
            "whats_up" => Some("whats_up"),
            "hobbies" => Some("hobbies"),
            "food" => Some("food"),
            "coffee" => Some("coffee"),
            "music" => Some("music"),
            "movies" => Some("movies"),
            "games" => Some("games"),
            "pets" => Some("pets"),
            "favorite_color" => Some("favorite_color"),
            "work" => Some("work"),
            "sleep" => Some("sleep"),
            "books" => Some("books"),
            "travel" => Some("travel"),
            "sport" => Some("sport"),
            "nature" => Some("nature"),
            "weekend" => Some("weekend"),
            "seasons" => Some("seasons"),
            "dreams" => Some("dreams"),
            _ => None,
        }
    }

    fn memory_note(&self, intent_name: &str) -> String {
        match intent_name {
            "coffee" => {
                if first_matching(&self.memory.likes, &["кофе"]).is_some() {
                    " Кстати, помню, что ты любишь кофе.".to_string()
                } else if first_matching(&self.memory.dislikes, &["кофе"]).is_some() {
                    " Кстати, помню, что кофе тебе не нравится.".to_string()
                } else {
                    String::new()
                }
            }
            "music" => match first_matching(
                &self.memory.likes,
                &["музык", "пес", "джаз", "рок", "классик", "lo-fi"],
            ) {
                Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                None => String::new(),
            },
            "movies" => {
                match first_matching(&self.memory.likes, &["фильм", "кино", "сериал", "аниме"])
                {
                    Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                    None => String::new(),
                }
            }
            "books" => {
                let value = first_matching(&self.memory.likes, &["книг", "чита", "литератур"])
                    .or_else(|| {
                        first_matching(&self.memory.hobbies, &["книг", "чита", "литератур"])
                    });
                match value {
                    Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                    None => String::new(),
                }
            }
            "games" => {
                let value = first_matching(&self.memory.likes, &["игр", "гейм"])
                    .or_else(|| first_matching(&self.memory.hobbies, &["игр", "гейм"]));
                match value {
                    Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                    None => String::new(),
                }
            }
            "sport" => {
                let value = first_matching(
                    &self.memory.likes,
                    &["спорт", "бег", "трениров", "футбол", "йог"],
                )
                .or_else(|| {
                    first_matching(
                        &self.memory.hobbies,
                        &["спорт", "бег", "трениров", "футбол", "йог"],
                    )
                });
                match value {
                    Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                    None => String::new(),
                }
            }
            "travel" => {
                let value = first_matching(
                    &self.memory.likes,
                    &["путешеств", "поездк", "отпуск", "стран", "туризм"],
                )
                .or_else(|| {
                    first_matching(
                        &self.memory.plans,
                        &["путешеств", "поездк", "отпуск", "стран", "туризм"],
                    )
                });
                match value {
                    Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                    None => String::new(),
                }
            }
            "food" => match first_matching(
                &self.memory.likes,
                &[
                    "кофе",
                    "чай",
                    "пицц",
                    "суши",
                    "шоколад",
                    "морожен",
                    "паст",
                    "борщ",
                    "блин",
                    "сыр",
                    "фрукт",
                ],
            ) {
                Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                None => String::new(),
            },
            "pets" => match self.memory.pets.first() {
                Some(value) => format!(" Кстати, помню, что у тебя есть {}.", value),
                None => String::new(),
            },
            "favorite_color" => match first_matching(
                &self.memory.likes,
                &[
                    "красн",
                    "син",
                    "зелен",
                    "желт",
                    "бел",
                    "черн",
                    "фиолет",
                    "оранж",
                    "розов",
                    "голуб",
                ],
            ) {
                Some(value) => format!(" Кстати, помню, что тебе нравится {}.", value),
                None => String::new(),
            },
            "hobbies" => match self.memory.hobbies.first() {
                Some(value) => format!(" А у тебя, как я помню, увлечение такое: {}.", value),
                None => String::new(),
            },
            _ => String::new(),
        }
    }

    fn compose(&mut self, index: usize) -> String {
        let mut effective = self.intents[index].name;

        match effective {
            "repeat" => {
                return self
                    .last_reply
                    .clone()
                    .unwrap_or_else(|| "Мне пока нечего повторять.".to_string());
            }
            "my_name" if self.memory.name.is_none() => {
                effective = "my_name_unknown";
            }
            "age_ask" if self.memory.age.is_none() => {
                effective = "age_unknown";
            }
            "user_location_ask" if self.memory.location.is_none() => {
                effective = "user_location_unknown";
            }
            "user_likes_ask" if self.memory.likes.is_empty() => {
                effective = "user_likes_unknown";
            }
            "user_dislikes_ask" if self.memory.dislikes.is_empty() => {
                effective = "user_dislikes_unknown";
            }
            "user_hobbies_ask" if self.memory.hobbies.is_empty() => {
                effective = "user_hobbies_unknown";
            }
            "user_pets_ask" if self.memory.pets.is_empty() => {
                effective = "user_pets_unknown";
            }
            "user_family_ask" if self.memory.family.is_empty() => {
                effective = "user_family_unknown";
            }
            "user_occupation_ask" if self.memory.occupation.is_none() => {
                effective = "user_occupation_unknown";
            }
            "user_study_ask" if self.memory.study.is_none() => {
                effective = "user_study_unknown";
            }
            "user_plans_ask" if self.memory.plans.is_empty() => {
                effective = "user_plans_unknown";
            }
            "user_birthday_ask" if self.memory.birthday.is_none() => {
                effective = "user_birthday_unknown";
            }
            "about_me" if self.memory.is_empty() => {
                effective = "about_unknown";
            }
            "and_you" => {
                if let Some(target) = self.mirror_target() {
                    let text = self.pick_named(target);
                    let mut answer = self.fill(text);
                    if target == "how_are_you" {
                        answer = drop_trailing_question(&answer);
                    }
                    let note = self.memory_note(target);
                    answer.push_str(&note);
                    return answer;
                }
            }
            _ => {}
        }

        let text = self.pick_named(effective);
        let mut answer = self.fill(text);
        let note = self.memory_note(effective);
        answer.push_str(&note);
        answer
    }

    fn memory_question(&self, piece: &str) -> Option<usize> {
        let text = joined_words(piece);
        let name = if contains_any(
            &text,
            &[
                "как меня зовут",
                "как меня звать",
                "помнишь мое имя",
                "знаешь мое имя",
                "ты знаешь как меня зовут",
                "скажи мое имя",
                "помнишь как меня зовут",
                "what is my name",
                "whats my name",
                "how am i called",
                "do you remember my name",
            ],
        ) || (text == "мое имя" && piece.contains('?'))
        {
            Some("my_name")
        } else if contains_any(
            &text,
            &[
                "сколько мне лет",
                "мой возраст",
                "ты знаешь мой возраст",
                "помнишь сколько мне лет",
                "угадай мой возраст",
                "помнишь мой возраст",
                "how old am i",
                "what is my age",
                "do you know my age",
            ],
        ) {
            Some("age_ask")
        } else if contains_any(
            &text,
            &[
                "когда у меня день рождения",
                "какой у меня день рождения",
                "дата моего рождения",
                "мой день рождения когда",
                "помнишь мой день рождения",
            ],
        ) {
            Some("user_birthday_ask")
        } else if contains_any(
            &text,
            &[
                "обо мне знаешь",
                "обо мне помнишь",
                "что ты обо мне",
                "что ты знаешь про меня",
                "расскажи что ты обо мне",
                "расскажи обо мне",
                "помнишь что нибудь обо мне",
                "помнишь что-нибудь обо мне",
            ],
        ) || (text.contains("обо мне")
            && contains_any(&text, &["что", "помнишь", "знаешь", "расскажи"]))
        {
            Some("about_me")
        } else if contains_any(
            &text,
            &[
                "где я живу",
                "в каком городе я живу",
                "в какой стране я живу",
                "где я сейчас живу",
                "помнишь где я живу",
                "ты знаешь где я живу",
                "какой город у меня",
                "where do i live",
                "in which city do i live",
                "do you remember where i live",
            ],
        ) {
            Some("user_location_ask")
        } else if contains_any(
            &text,
            &[
                "кем я работаю",
                "где я работаю",
                "какая у меня профессия",
                "какая у меня работа",
                "чем я работаю",
                "что у меня по работе",
            ],
        ) {
            Some("user_occupation_ask")
        } else if contains_any(
            &text,
            &[
                "где я учусь",
                "что я изучаю",
                "какая у меня учеба",
                "где я студент",
                "я студент или",
            ],
        ) {
            Some("user_study_ask")
        } else if contains_any(
            &text,
            &["что я не люблю", "что мне не нравится", "чего я не люблю"],
        ) {
            Some("user_dislikes_ask")
        } else if contains_any(
            &text,
            &[
                "чем я увлекаюсь",
                "какое у меня хобби",
                "какие у меня хобби",
                "чем я люблю заниматься",
                "мои хобби какие",
            ],
        ) {
            Some("user_hobbies_ask")
        } else if contains_any(
            &text,
            &[
                "что я люблю",
                "что мне нравится",
                "что я обожаю",
                "какие мои любимые",
                "мои любимые вещи",
                "что я люблю делать",
            ],
        ) {
            Some("user_likes_ask")
        } else if (text.contains("есть ли у меня")
            || text.contains("как зовут моего")
            || text.contains("как зовут мою")
            || text.contains("какой у меня питомец")
            || text.contains("кто мой питомец"))
            && contains_any(
                &text,
                &[
                    "кот",
                    "кошк",
                    "соба",
                    "питомец",
                    "щенок",
                    "хомяк",
                    "попугай",
                ],
            )
        {
            Some("user_pets_ask")
        } else if (text.contains("есть ли у меня")
            || text.contains("кто моя семья")
            || text.contains("кто мои родители"))
            && contains_any(
                &text,
                &[
                    "брат",
                    "сестр",
                    "мама",
                    "папа",
                    "сын",
                    "дочь",
                    "муж",
                    "жен",
                    "дедушк",
                    "бабушк",
                    "семь",
                    "родител",
                ],
            )
        {
            Some("user_family_ask")
        } else if contains_any(
            &text,
            &[
                "какие у меня планы",
                "что я планирую",
                "какой у меня план",
                "мои планы",
            ],
        ) {
            Some("user_plans_ask")
        } else {
            None
        };

        name.and_then(|intent| self.by_name.get(intent).copied())
    }

    fn natural_forget(&self, piece: &str) -> Option<String> {
        let text = joined_words(piece);
        for prefix in ["забудь ", "удали ", "забыть "] {
            if let Some(rest) = text.strip_prefix(prefix) {
                return Some(rest.to_string());
            }
        }
        None
    }

    fn ack_for_event(&mut self, event: &MemoryEvent) -> String {
        let intent = match event.key {
            "name" => {
                if event.value == "Илья" {
                    "name_tell_creator"
                } else if event.is_update {
                    "name_update"
                } else {
                    "name_tell"
                }
            }
            "age" => {
                if event.is_update {
                    "age_update"
                } else {
                    "age_tell"
                }
            }
            "location" => {
                if event.is_update {
                    "city_update"
                } else {
                    "city_tell"
                }
            }
            "occupation" => {
                if event.is_update {
                    "occupation_update"
                } else {
                    "occupation_tell"
                }
            }
            "study" => {
                if event.is_update {
                    "study_update"
                } else {
                    "study_tell"
                }
            }
            "birthday" => {
                if event.is_update {
                    "birthday_update"
                } else {
                    "birthday_tell"
                }
            }
            "hobbies" => "hobby_tell",
            "likes" => "like_tell",
            "dislikes" => "dislike_tell",
            "pets" => "pet_tell",
            "family" => "family_tell",
            "plans" => "plan_tell",
            "facts" => "fact_tell",
            _ => "fact_tell",
        };
        let text = self.pick_named(intent);
        if text.is_empty() {
            return format!("Запомнила: {}.", event.value);
        }
        self.fill_event(text, event)
    }

    fn intent_for_topic(&self, topic: &str) -> Option<usize> {
        let synonyms: &[(&[&str], &str)] = &[
            (&["собак", "кошек", "кот", "питом"], "pets"),
            (&["музык", "песен", "песн"], "music"),
            (&["книг", "чита"], "books"),
            (&["фильм", "кино", "сериал"], "movies"),
            (&["игр"], "games"),
            (&["спорт", "футбол", "бег"], "sport"),
            (&["путешеств", "поездк"], "travel"),
            (&["кофе"], "coffee"),
            (&["погод"], "weather"),
            (&["новост"], "news"),
        ];
        for word in joined_words(topic).split_whitespace() {
            for (prefixes, intent) in synonyms {
                if prefixes.iter().any(|prefix| word.starts_with(prefix)) {
                    if let Some(index) = self.by_name.get(*intent) {
                        return Some(*index);
                    }
                }
            }
            if let Some(index) = self.by_name.get(word) {
                return Some(*index);
            }
        }
        None
    }

    fn sre_speech_act(&self, joined: &str) -> Option<super::knowledge::nlg::SpeechAct> {
        use super::knowledge::nlg::SpeechAct;
        let mut words = joined.split_whitespace();
        let first = words.next()?;
        let second = words.next();
        if first == "почему"
            || first == "зачем"
            || second == Some("почему")
            || second == Some("зачем")
        {
            return Some(SpeechAct::AnswerWhy);
        }
        let has_cmp_word = contains_any(
            joined,
            &[
                "больше",
                "меньше",
                "сильнее",
                "слабее",
                "выше",
                "ниже",
                "быстрее",
                "медленнее",
            ],
        );
        if has_cmp_word && (first == "кто" || joined.contains(" или ")) {
            return Some(SpeechAct::Assert);
        }
        None
    }

    fn sre_candidate_labels(
        &self,
        piece: &str,
        topic_query: &Option<String>,
    ) -> Vec<(String, bool)> {
        fn push_label(
            labels: &mut Vec<(String, bool)>,
            seen: &mut HashSet<String>,
            text: &str,
            proper: bool,
        ) {
            let key = super::learning::normalize_text(text);
            if key.is_empty() || !seen.insert(key) {
                return;
            }
            labels.push((text.to_string(), proper));
        }
        let mut labels: Vec<(String, bool)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        if let Some(query) = topic_query {
            let query = query.trim();
            if !query.is_empty() {
                push_label(&mut labels, &mut seen, query, false);
            }
        }
        let mut capitalized_count = 0usize;
        for (index, raw) in piece.split_whitespace().enumerate() {
            if index == 0 || capitalized_count >= 4 {
                continue;
            }
            let word = raw.trim_matches(|c: char| !c.is_alphanumeric());
            let proper = word
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
                && word.chars().count() >= 2
                && word.chars().all(|c| c.is_alphabetic() || c == '-');
            if proper {
                push_label(&mut labels, &mut seen, word, true);
                capitalized_count += 1;
            }
        }
        let tokens = content_tokens(piece);
        for token in &tokens {
            let proper = token
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false);
            push_label(&mut labels, &mut seen, token, proper);
        }
        for pair in tokens.windows(2).take(4) {
            push_label(&mut labels, &mut seen, &pair.join(" "), false);
        }
        labels
    }

    fn sre_cmp_hint(&self, joined: &str) -> Option<super::knowledge::RelationType> {
        use super::knowledge::RelationType;
        if contains_any(joined, &["больше", "сильнее", "выше", "быстрее"]) {
            Some(RelationType::GreaterThan)
        } else if contains_any(joined, &["меньше", "слабее", "ниже", "медленнее"]) {
            Some(RelationType::LessThan)
        } else {
            None
        }
    }

    fn sre_answer(
        &mut self,
        piece: &str,
        act: super::knowledge::nlg::SpeechAct,
        flags: &DetailFlags,
        topic_query: &Option<String>,
    ) -> SreOutcome {
        use super::knowledge::nlg::{HallucinationRefusal, SpeechAct, SreQuery};
        use super::knowledge::{ResolveCtx, TraceStep};
        let labels = self.sre_candidate_labels(piece, topic_query);
        let owner = self.kg.user_node();
        let mut memo: HashMap<super::knowledge::NodeId, super::knowledge::NodeId> = HashMap::new();
        let mut entities: Vec<super::knowledge::NodeId> = Vec::new();
        let mut seen_canon: HashSet<super::knowledge::NodeId> = HashSet::new();
        let mut resolve_steps: Vec<TraceStep> = Vec::new();
        for (label, proper) in labels.iter().take(16) {
            let ctx = ResolveCtx {
                kind: None,
                owner,
                proper: *proper,
            };
            if let Some(resolved) = self.kg.resolve_with_memo(label, &ctx, &mut memo) {
                let canon = self.kg.canonical_with_memo(resolved.id, &mut memo);
                if seen_canon.insert(canon) {
                    entities.push(canon);
                    resolve_steps.push(TraceStep {
                        rule: resolved.rule,
                        edge: None,
                        node: Some(resolved.id),
                        text_ru: format!(
                            "«{}» распознано как узел графа знаний",
                            label
                        ),
                        confidence_before: 1.0,
                        confidence_after: resolved.score,
                    });
                }
            }
        }
        let (subject, object) = match act {
            SpeechAct::AnswerWhy => {
                if entities.len() >= 2 {
                    (entities[0], Some(entities[1]))
                } else if entities.len() == 1 {
                    let obj = self
                        .last_wiki
                        .as_ref()
                        .and_then(|topic| {
                            self.kg.resolve_id(
                                &topic.title,
                                &ResolveCtx {
                                    kind: None,
                                    owner,
                                    proper: true,
                                },
                            )
                        })
                        .map(|id| self.kg.canonical(id));
                    match obj {
                        Some(other) if other != entities[0] => (entities[0], Some(other)),
                        _ => return SreOutcome::Skip,
                    }
                } else {
                    return SreOutcome::Skip;
                }
            }
            SpeechAct::Assert => {
                if entities.len() < 2 {
                    return SreOutcome::Skip;
                }
                (entities[0], Some(entities[1]))
            }
            _ => return SreOutcome::Skip,
        };
        let joined = joined_words(piece);
        let hint = if act == SpeechAct::Assert {
            self.sre_cmp_hint(&joined)
        } else {
            None
        };
        let style = super::knowledge::nlg::style_from_flags(
            flags,
            Some(self.nlg_state.last_style()),
            false,
        );
        let recent: Vec<String> = self
            .context
            .turns()
            .iter()
            .rev()
            .filter(|turn| turn.role == "assistant")
            .take(4)
            .map(|turn| turn.text.clone())
            .collect();
        let query = SreQuery {
            act,
            subject,
            object,
            relation_hint: hint,
            style,
            recent_assistant: recent,
            last_topic: object.or(Some(subject)),
            is_followup: false,
            resolve_steps,
        };
        let now = super::learning::now_unix();
        match super::knowledge::nlg::synthesize(&self.kg, &query, &mut self.nlg_state, now) {
            Ok(generated) => {
                let trace = self.kg.make_trace(
                    piece,
                    self.turns,
                    Some(act.as_str().to_string()),
                    generated.trace_steps.clone(),
                    generated.sources.clone(),
                    generated.sources.clone(),
                    generated.confidence,
                );
                if let Some(path) =
                    super::knowledge::KnowledgeGraph::trace_path_from_learned(&self.learned)
                {
                    self.kg.append_trace_file(&trace, &path);
                }
                self.trace_ring.push_back(trace.clone());
                if self.trace_ring.len() > 16 {
                    self.trace_ring.pop_front();
                }
                self.last_trace = Some(trace);
                self.last_sre_topic = Some(self.kg.display_label(subject));
                let content = self.apply_personality_marker(
                    generated.content,
                    piece,
                    super::personality::MarkerMode::Sre,
                    None,
                );
                SreOutcome::Answer(content)
            }
            Err(refusal) => {
                if act == SpeechAct::AnswerWhy
                    && matches!(
                        refusal,
                        HallucinationRefusal::NoCausalSupport
                            | HallucinationRefusal::LowConfidence { .. }
                    )
                {
                    SreOutcome::NoCausal {
                        subject_label: self.kg.display_label(subject),
                    }
                } else {
                    SreOutcome::Skip
                }
            }
        }
    }

    fn piece_parts(&mut self, piece: &str, parts: &mut Vec<Part>) -> bool {
        let trimmed = piece.trim();
        if trimmed.is_empty() {
            return false;
        }

        {
            let joined_piece = joined_words(trimmed);
            if let Some(answer) = self.natural_code_action(&joined_piece, trimmed) {
                self.topic_is_wiki = false;
                parts.push(Part::Text(answer));
                return true;
            }
        }

        if let Some(rest) = self.natural_forget(trimmed) {
            let forget_all = matches!(
                rest.as_str(),
                "все"
                    | "всю"
                    | "все полностью"
                    | "всю информацию"
                    | "обо мне"
                    | "все обо мне"
                    | "про все"
                    | "про всю"
                    | "все про"
            ) || rest.starts_with("все обо");
            let answer = if forget_all {
                self.forget_all()
            } else {
                self.forget_one(&rest)
            };
            self.topic_is_wiki = false;
            parts.push(Part::Text(answer));
            return true;
        }

        if let Some(index) = self.memory_question(trimmed) {
            let answer = self.compose(index);
            self.topic_is_wiki = false;
            parts.push(Part::Text(answer));
            return true;
        }

        let joined_piece = joined_words(trimmed);
        if matches!(
            joined_piece.as_str(),
            "мне нравится" | "я люблю" | "мне не нравится" | "я не люблю" | "нравится"
        ) {
            self.topic_is_wiki = false;
            parts.push(Part::Text(
                "Что именно? Напишите, что нравится, и я запомню."
                    .to_string(),
            ));
            return true;
        }
        if joined_piece.contains("завтра")
            && contains_any(
                &joined_piece,
                &[
                    "какой день",
                    "какое число",
                    "какая дата",
                    "какой сегодня",
                    "что завтра",
                ],
            )
        {
            let tomorrow = Local::now() + Duration::days(1);
            let weekday = WEEKDAYS[tomorrow.weekday().num_days_from_sunday() as usize];
            let month = MONTHS[tomorrow.month() as usize - 1];
            self.topic_is_wiki = false;
            parts.push(Part::Text(format!(
                "Завтра будет {}, {} {} {} года.",
                weekday,
                tomorrow.day(),
                month,
                tomorrow.year()
            )));
            return true;
        }
        for prefix in ["который час в ", "сколько времени в ", "какое время в "] {
            if let Some(place) = joined_piece.strip_prefix(prefix) {
                let place = place.trim();
                if !place.is_empty() && place != "сегодня" {
                    let now = Local::now();
                    self.topic_is_wiki = false;
                    parts.push(Part::Text(format!(
                        "Я показываю время этого компьютера — {:02}:{:02}, а время для другого города у меня нет. Посмотрите, пожалуйста, там на часы или на телефон.",
                        now.hour(),
                        now.minute()
                    )));
                    return true;
                }
            }
        }

        let flags = self.effective_flags(trimmed);
        let topic_query = explicit_topic_query(trimmed);

        if self.sentence_multi_clause
            && self.sentence_has_topic
            && topic_query.is_none()
            && content_tokens(trimmed).is_empty()
        {
            return false;
        }

        if topic_query.is_none()
            && (flags.expansion
                || flags.aspect != wikipedia::WikiAspect::General
                || flags.explain
                || flags.simple
                || flags.stepwise
                || flags.style != wikipedia::WikiStyle::Neutral)
        {
            let (_raw_intent, score) = self.classify_scored(trimmed);
            if score < 0.75 {
                if let Some(answer) = self.follow_up_answer(trimmed, &flags) {
                    parts.push(Part::Text(answer));
                    return true;
                }
            }
        }

        if self.search_enabled {
            if let Some(query) = explicit_web_query(trimmed) {
                let query = query.trim().to_string();
                if query.is_empty() {
                    let answer = self.web_need_query();
                    parts.push(Part::Text(answer));
                } else if let Some(answer) = self.web_answer(&query, true) {
                    parts.push(Part::Text(answer));
                }
                return true;
            }
        }

        if self.search_enabled {
            if let Some(query) = explicit_wiki_query(trimmed) {
                let query = query.trim().to_string();
                if query.is_empty() || wiki_query_is_marker_only(&query) {
                    let answer = self.wiki_need_query();
                    parts.push(Part::Text(answer));
                } else {
                    let request = wikipedia::WikiRequest {
                        level: flags.level_hint.unwrap_or(wikipedia::DetailLevel::Normal),
                        aspect: flags.aspect,
                        simple: flags.simple,
                        stepwise: flags.stepwise,
                        style: flags.style,
                    };
                    if let Some(answer) =
                        self.wiki_answer_with(&query, true, &request, false)
                    {
                        parts.push(Part::Text(answer));
                    }
                }
                return true;
            }
        }

        let events = self.memory.learn_from(trimmed);
        if !events.is_empty() {
            self.topic_is_wiki = false;
            self.memory.save();
            {
                let mem = self.memory.clone();
                self.kg.rebuild_from_memory(&mem);
                self.kg_dirty = true;
            }
            for event in &events {
                let answer = self.ack_for_event(event);
                parts.push(Part::Text(answer));
            }
            if let Some(result) = evaluate(trimmed) {
                let answer = match result {
                    Ok(value) => {
                        let text = self.pick_named("math");
                        text.replace("{result}", &value)
                    }
                    Err(()) => self.pick_named("math_error").to_string(),
                };
                parts.push(Part::Text(answer));
                return true;
            }
            let has_request_verb = joined_piece.split_whitespace().any(|word| {
                matches!(
                    word,
                    "расскажи"
                        | "покажи"
                        | "назови"
                        | "загадай"
                        | "напиши"
                        | "придумай"
                        | "пошути"
                        | "рассказать"
                        | "ответь"
                )
            });
            if has_request_verb {
                let (raw_intent, score) = self.classify_scored(trimmed);
                if score >= 0.5 {
                    if let Some(index) = raw_intent {
                        parts.push(Part::Intent(index));
                    }
                }
            }
            return true;
        }

        if let Some(result) = evaluate(trimmed) {
            let answer = match result {
                Ok(value) => {
                    let text = self.pick_named("math");
                    text.replace("{result}", &value)
                }
                Err(()) => self.pick_named("math_error").to_string(),
            };
            self.topic_is_wiki = false;
            parts.push(Part::Text(answer));
            return true;
        }

        let wants_detail = flags.level_hint.is_some()
            || flags.simple
            || flags.stepwise
            || flags.style != wikipedia::WikiStyle::Neutral;
        if wants_detail {
            if let Some(query) = &topic_query {
                let request = wikipedia::WikiRequest {
                    level: flags.level_hint.unwrap_or(wikipedia::DetailLevel::Normal),
                    aspect: flags.aspect,
                    simple: flags.simple,
                    stepwise: flags.stepwise,
                    style: flags.style,
                };
                if let Some(answer) = self.wiki_answer_with(query, false, &request, false) {
                    parts.push(Part::Text(answer));
                    return true;
                }
            }
        }

        if self.sre_enabled {
            if let Some(act) = self.sre_speech_act(&joined_piece) {
                match self.sre_answer(trimmed, act, &flags, &topic_query) {
                    SreOutcome::Answer(answer) => {
                        self.topic_is_wiki = false;
                        parts.push(Part::Text(answer));
                        return true;
                    }
                    SreOutcome::NoCausal { subject_label } => {
                        self.topic_is_wiki = false;
                        parts.push(Part::Text(format!(
                            "Я не знаю точной причины, но могу рассказать факты о {} — в моих знаниях нет надёжной причинной связи.",
                            subject_label
                        )));
                        return true;
                    }
                    SreOutcome::Skip => {}
                }
            }
        }

        let (raw_intent, score) = self.classify_scored(trimmed);
        let intent = if score >= THRESHOLD { raw_intent } else { None };

        if score < 0.65 {
            let generic_query = generic_wiki_query(trimmed);
            let single_topic = if self.sentence_multi_clause && content_tokens(trimmed).len() == 1 {
                Some(trimmed.to_string())
            } else {
                None
            };
            let explicit_single =
                single_topic.is_some() && topic_query.is_none() && generic_query.is_none();
            if let Some(query) = topic_query
                .clone()
                .or_else(|| generic_query.clone())
                .or_else(|| single_topic.clone())
            {
                let request = wikipedia::WikiRequest {
                    level: flags.level_hint.unwrap_or(wikipedia::DetailLevel::Normal),
                    aspect: flags.aspect,
                    simple: flags.simple,
                    stepwise: flags.stepwise,
                    style: flags.style,
                };
                if let Some(answer) =
                    self.wiki_answer_with(&query, explicit_single, &request, false)
                {
                    parts.push(Part::Text(answer));
                    return true;
                }
            }
        }

        if let Some(index) = intent {
            let intent_name = self.intents[index].name;
            if intent_name == "repeat" {
                let bare_continuation = {
                    let words: Vec<String> = joined_words(trimmed)
                        .split_whitespace()
                        .map(String::from)
                        .collect();
                    !words.is_empty()
                        && words.iter().all(|word| {
                            matches!(
                                word.as_str(),
                                "еще" | "давай" | "раз" | "пожалуйста" | "ну"
                            )
                        })
                };
                if bare_continuation {
                    if let Some(previous) = self.last_intent {
                        let previous_name = self.intents[previous].name;
                        if matches!(
                            previous_name,
                            "joke" | "fun_fact" | "riddle" | "story" | "quote" | "motivation"
                        ) {
                            parts.push(Part::Intent(previous));
                            return true;
                        }
                    }
                }
            }
            if matches!(
                intent_name,
                "age_bot" | "creator" | "identity" | "abilities" | "how_are_you"
            ) {
                if let Some(topic) = &topic_query {
                    let topic_words: Vec<String> = joined_words(topic)
                        .split_whitespace()
                        .map(String::from)
                        .collect();
                    let self_topic = topic_words.iter().any(|word| {
                        matches!(
                            word.as_str(),
                            "ты" | "тебя" | "тебе" | "себя" | "вы" | "вас"
                        )
                    });
                    if !self_topic {
                        if self.search_enabled {
                            let request = wikipedia::WikiRequest {
                                level: flags
                                    .level_hint
                                    .unwrap_or(wikipedia::DetailLevel::Normal),
                                aspect: flags.aspect,
                                simple: flags.simple,
                                stepwise: flags.stepwise,
                                style: flags.style,
                            };
                            if let Some(answer) =
                                self.wiki_answer_with(topic, false, &request, false)
                            {
                                parts.push(Part::Text(answer));
                                return true;
                            }
                        }
                        if let Some(remapped) = self.intent_for_topic(topic) {
                            parts.push(Part::Intent(remapped));
                            return true;
                        }
                        return false;
                    }
                }
            }
            parts.push(Part::Intent(index));
            return true;
        }

        false
    }

    fn sentence_parts(&mut self, sentence: &str, parts: &mut Vec<Part>) {
        let before = parts.len();
        let clauses = split_clauses(sentence);
        let multi_clause =
            clauses.len() > 1 || clauses.iter().any(|clause| split_and(clause).len() > 1);

        let previous_flags = self.sentence_flags.take();
        let previous_multi = self.sentence_multi_clause;
        let previous_has_topic = self.sentence_has_topic;
        self.sentence_flags = Some(flags_from_text(sentence));
        self.sentence_multi_clause = multi_clause;
        self.sentence_has_topic = explicit_topic_query(sentence).is_some();

        for clause in &clauses {
            let clause_words = joined_words(clause);
            let memory_trigger = contains_any(
                &clause_words,
                &[
                    "люблю",
                    "нравится",
                    "обожаю",
                    "ненавижу",
                    "увлекаюсь",
                    "планирую",
                    "собираюсь",
                ],
            );
            let pieces = if memory_trigger {
                vec![clause.clone()]
            } else {
                split_and(clause)
            };

            if pieces.len() > 1 {
                for piece in &pieces {
                    self.piece_parts(piece, parts);
                }
            } else {
                self.piece_parts(clause, parts);
            }
        }

        if parts.len() == before {
            self.sentence_multi_clause = false;
            self.piece_parts(sentence, parts);
        }

        self.sentence_flags = previous_flags;
        self.sentence_multi_clause = previous_multi;
        self.sentence_has_topic = previous_has_topic;
    }

    fn respond(&mut self, input: &str) -> String {
        if joined_words(input).trim().is_empty() {
            return "Напишите что-нибудь, и я с радостью отвечу.".to_string();
        }
        let mut parts: Vec<Part> = Vec::new();

        for sentence in split_sentences(input) {
            if is_time_and_date(&sentence) {
                let clauses = split_clauses(&sentence);
                if clauses.len() > 1
                    && clauses
                        .iter()
                        .any(|clause| !is_time_and_date(clause))
                {
                    for clause in &clauses {
                        if is_time_and_date(clause) {
                            let text = self.pick_named("time_date");
                            self.topic_is_wiki = false;
                            parts.push(Part::Text(self.fill(text)));
                        } else {
                            self.sentence_parts(clause, &mut parts);
                        }
                    }
                } else {
                    let text = self.pick_named("time_date");
                    self.topic_is_wiki = false;
                    parts.push(Part::Text(self.fill(text)));
                }
            } else {
                self.sentence_parts(&sentence, &mut parts);
            }
        }

        let mut seen: Vec<usize> = Vec::new();
        let mut seen_texts: Vec<String> = Vec::new();
        let mut unique: Vec<Part> = Vec::new();

        for part in parts {
            match part {
                Part::Intent(index) => {
                    if seen.contains(&index) {
                        continue;
                    }
                    seen.push(index);
                    unique.push(Part::Intent(index));
                }
                Part::Text(text) => {
                    let key = joined_words(&text);
                    if !seen_texts.contains(&key) {
                        seen_texts.push(key);
                        unique.push(Part::Text(text));
                    }
                }
            }

            if unique.len() >= MAX_PARTS {
                break;
            }
        }

        if unique.is_empty() {
            let mut text = self.pick_named("fallback").to_string();
            if !self.search_enabled {
                for _ in 0..6 {
                    if !text.contains("википедии") && !text.contains("Википедии") {
                        break;
                    }
                    text = self.pick_named("fallback").to_string();
                }
            }
            return text;
        }

        let total = unique.len();
        let mut answers: Vec<String> = Vec::new();
        let mut last_intent = None;
        let mut last_was_intent = false;

        let mut previous_intent: Option<&'static str> = None;
        for (position, part) in unique.into_iter().enumerate() {
            let text = match part {
                Part::Text(text) => {
                    last_was_intent = false;
                    previous_intent = None;
                    text
                }
                Part::Intent(index) => {
                    last_was_intent = true;
                    let current_name = self.intents[index].name;
                    let strip_question =
                        previous_intent == Some("fine") && current_name == "how_are_you";
                    if current_name == "and_you" {
                        if let Some(previous) = previous_intent {
                            if let Some(previous_index) = self.by_name.get(previous) {
                                self.last_intent = Some(*previous_index);
                            }
                        }
                    }
                    let text = self.compose(index);
                    let text = if strip_question {
                        drop_trailing_question(&text)
                    } else {
                        text
                    };
                    let text = self.apply_personality_marker(
                        text,
                        input,
                        super::personality::MarkerMode::Chat,
                        Some(current_name),
                    );
                    previous_intent = Some(current_name);
                    last_intent = Some(index);
                    text
                }
            };

            if position + 1 < total {
                answers.push(drop_trailing_question(&text));
            } else {
                answers.push(text);
            }
        }

        if last_was_intent {
            self.topic_is_wiki = false;
        }
        self.last_reply_intent = last_intent;
        if last_intent.is_some() {
            self.last_intent = last_intent;
        }

        answers.join(" ")
    }

    pub fn context_report(&self) -> String {
        let mut report = self.context.report();
        if let Some(topic) = &self.last_wiki {
            let level = match topic.level {
                wikipedia::DetailLevel::Brief => "краткий",
                wikipedia::DetailLevel::Normal => "обычный",
                wikipedia::DetailLevel::Detailed => "подробный",
                wikipedia::DetailLevel::Maximal => "максимальный",
            };
            report.push_str(&format!(
                "\nСейчас обсуждаем: «{}» (последний уровень подробностей: {}).",
                topic.title, level
            ));
        }
        report
    }

    pub fn reset_conversation(&mut self) {
        self.context = ConversationContext::new();
        self.last_wiki = None;
        self.topic_is_wiki = false;
        self.last_intent = None;
        self.last_reply_intent = None;
        self.last_input = None;
        self.last_reply = None;
        self.last_trace = None;
        self.last_sre_topic = None;
        self.pending = None;
        self.personality = super::personality::PersonalityEngine::new();
        self.trace_ring.clear();
        self.wiki_tried.clear();
        self.wiki_full_failed.clear();
        self.turns = 0;
        self.delete_session_file();
    }

    pub fn reply(&mut self, input: &str) -> String {
        let truncated: String = input.chars().take(20_000).collect();
        let input: &str = if input.chars().count() > 20_000 {
            &truncated
        } else {
            input
        };
        self.turns += 1;
        self.personality.begin_turn();
        self.last_input = Some(input.to_string());
        self.last_reply_intent = None;
        self.last_trace = None;
        self.wiki_tried.clear();
        let prechecked = {
            let lowered = input.trim().to_lowercase().replace('ё', "е");
            let file_cmd = [
                "создай файл ",
                "создай папку ",
                "удали файл ",
                "удали папку ",
                "покажи файл ",
                "прочитай файл ",
                "открой файл ",
            ]
            .iter()
            .any(|prefix| lowered.starts_with(prefix));
            if file_cmd {
                let joined = joined_words(input);
                self.natural_code_action(&joined, input)
            } else if lowered.contains("что делает")
                && (input.contains("fn ")
                    || input.contains("let ")
                    || input.contains("struct ")
                    || input.contains("match"))
            {
                Some(super::neuro_rust::explain_code(input))
            } else {
                let code_verb = ["напиши", "сделай", "реализуй", "создай", "собери"]
                    .iter()
                    .any(|verb| lowered.starts_with(verb) || lowered.contains(&format!(" {} ", verb)));
                let code_topic = lowered.contains("rust")
                    || lowered.contains("раст")
                    || lowered.contains("код")
                    || lowered.contains("функци")
                    || lowered.contains("сервер")
                    || lowered.contains("игру")
                    || lowered.contains("калькулятор")
                    || lowered.contains("парсер")
                    || lowered.contains("структур");
                if code_verb && code_topic {
                    self.neuro_rust_generate(input)
                } else {
                    None
                }
            }
        };
        let answer = match prechecked {
            Some(text) => {
                self.topic_is_wiki = false;
                text
            }
            None => self.respond(input),
        };
        self.context.push("user", input);
        self.context.push("assistant", &answer);
        self.last_reply = Some(answer.clone());
        self.save_session();
        self.kg_turns_since_prune += 1;
        if self.kg_turns_since_prune >= 20 {
            self.kg_turns_since_prune = 0;
            if self.kg.node_count() > 0 {
                let (protected_nodes, protected_edges) = self.trace_protected_ids();
                let removed = self
                    .kg
                    .prune_weak(super::learning::now_unix(), &protected_nodes, &protected_edges);
                self.kg_last_prune_turn = self.turns;
                self.kg_last_pruned = removed;
                if removed > 0 {
                    self.kg_dirty = true;
                }
            }
            if self.kg_dirty {
                self.kg.save();
                self.kg_dirty = false;
            }
        }
        answer
    }
}
