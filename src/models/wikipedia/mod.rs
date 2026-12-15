use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub mod text;

use text::{
    capitalize, clean_wiki_text, excluded_heading, fingerprint, parse_sections, split_sentences,
    wiki_url,
};

const API_URL: &str = "https://ru.wikipedia.org/w/api.php";

const USER_AGENT: &str = concat!(
    "Whyed-Code/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/milsidie)"
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DetailLevel {
    Brief,
    Normal,
    Detailed,
    Maximal,
}

impl DetailLevel {
    pub fn next(self) -> Self {
        match self {
            DetailLevel::Brief => DetailLevel::Normal,
            DetailLevel::Normal => DetailLevel::Detailed,
            DetailLevel::Detailed => DetailLevel::Maximal,
            DetailLevel::Maximal => DetailLevel::Maximal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WikiAspect {
    General,
    History,
    Creator,
    Characteristics,
    Functioning,
    Types,
    Food,
    Application,
    ProsCons,
    Composition,
    Interesting,
}

impl WikiAspect {
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            WikiAspect::General => &[],
            WikiAspect::History => &[
                "истори",
                "происхожден",
                "появлен",
                "этимолог",
                "одомашниван",
            ],
            WikiAspect::Creator => &[
                "придумал",
                "придумала",
                "изобрел",
                "изобрела",
                "создател",
                "основал",
                "основала",
                "разработал",
                "разработала",
                "сконструировал",
                "автор",
            ],
            WikiAspect::Characteristics => &[
                "особенност",
                "характер",
                "свойств",
                "внешн",
                "морфолог",
                "анатоми",
                "признак",
                "описан",
            ],
            WikiAspect::Functioning => &[
                "принцип",
                "механизм",
                "устройств",
                "функционир",
                "протекает",
                "осуществляется",
                "преобразу",
                "образует",
                "этап",
                "фаз",
            ],
            WikiAspect::Types => &[
                "классификац",
                "разновидност",
                "подвид",
                "пород",
                "сорт",
                "семейств",
                "отряд",
                "группы",
                "виды",
            ],
            WikiAspect::Food => &[
                "пита",
                "рацион",
                "корм",
                "пищевар",
                "питается",
                "едят",
                "охот",
            ],
            WikiAspect::Application => &["примен", "использу", "употребл", "назначен"],
            WikiAspect::ProsCons => &[
                "преимущ",
                "недостат",
                "достоинств",
                "выгод",
                "плюс",
                "минус",
            ],
            WikiAspect::Composition => &[
                "состо",
                "состав",
                "структур",
                "компонент",
                "элемент",
                "устройств",
            ],
            WikiAspect::Interesting => {
                &["интересн", "факт", "любопытн", "удивительн", "особенност"]
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WikiStyle {
    #[default]
    Neutral,
    Simple,
    Academic,
    Conversational,
    Child,
    Humorous,
    Slang,
}

#[derive(Clone, Copy)]
pub struct WikiRequest {
    pub level: DetailLevel,
    pub aspect: WikiAspect,
    pub simple: bool,
    pub stepwise: bool,
    pub style: WikiStyle,
}

impl Default for WikiRequest {
    fn default() -> Self {
        Self {
            level: DetailLevel::Normal,
            aspect: WikiAspect::General,
            simple: false,
            stepwise: false,
            style: WikiStyle::Neutral,
        }
    }
}

#[derive(Clone)]
pub struct WikiSummary {
    pub title: String,
    pub summary: String,
    pub url: String,
    pub selected: Vec<String>,
}

#[derive(Clone)]
pub struct WikiSection {
    pub heading: String,
    pub text: String,
}

#[derive(Clone)]
pub struct WikiArticle {
    pub title: String,
    pub url: String,
    pub sections: Vec<WikiSection>,
}

#[derive(Clone, Serialize, Deserialize)]
struct CacheSection {
    heading: String,
    text: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct CacheFile {
    ts: i64,
    full: bool,
    title: String,
    url: String,
    sections: Vec<CacheSection>,
}

const INTRO_CACHE_MAX_AGE: i64 = 30 * 24 * 3600;
const FULL_CACHE_MAX_AGE: i64 = 14 * 24 * 3600;

fn cache_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn cache_hash(value: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in fingerprint(value).as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

pub fn wiki_cache_dir() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("WHYED_CACHE_DIR") {
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".whyed_cache").join("wiki"))
}

pub fn save_article_cache(dir: &Path, key: &str, article: &WikiArticle, full: bool) {
    let _ = fs::create_dir_all(dir);
    let entry = CacheFile {
        ts: cache_now(),
        full,
        title: article.title.clone(),
        url: article.url.clone(),
        sections: article
            .sections
            .iter()
            .map(|section| CacheSection {
                heading: section.heading.clone(),
                text: section.text.clone(),
            })
            .collect(),
    };
    let Ok(text) = serde_json::to_string(&entry) else {
        return;
    };
    let _ = fs::write(dir.join(format!("{}.json", cache_hash(key))), text);
}

pub fn load_article_cache(
    dir: &Path,
    key: &str,
    require_full: bool,
    max_age_secs: i64,
) -> Option<WikiArticle> {
    let text = fs::read_to_string(dir.join(format!("{}.json", cache_hash(key)))).ok()?;
    let entry: CacheFile = serde_json::from_str(&text).ok()?;
    if require_full && !entry.full {
        return None;
    }
    let age = cache_now() - entry.ts;
    if age < 0 || age > max_age_secs {
        return None;
    }
    if entry.title.is_empty() || entry.sections.is_empty() {
        return None;
    }
    Some(WikiArticle {
        title: entry.title,
        url: entry.url,
        sections: entry
            .sections
            .into_iter()
            .map(|section| WikiSection {
                heading: section.heading,
                text: section.text,
            })
            .collect(),
    })
}

fn cached_article(key: &str, require_full: bool, max_age_secs: i64) -> Option<WikiArticle> {
    let dir = wiki_cache_dir()?;
    load_article_cache(&dir, key, require_full, max_age_secs)
}

pub fn cached_intro_article(query: &str) -> Option<WikiArticle> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    cached_article(query, false, INTRO_CACHE_MAX_AGE)
}

fn store_article_cache(key: &str, article: &WikiArticle, full: bool) {
    if let Some(dir) = wiki_cache_dir() {
        save_article_cache(&dir, key, article, full);
    }
}

#[derive(Debug)]
pub enum WikiMiss {
    Insufficient,
    NoMore,
}

pub enum WikiError {
    Unavailable,
}

#[derive(Deserialize)]
struct SearchResponse {
    query: SearchQuery,
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    searchinfo: Option<SearchInfo>,
}

#[derive(Deserialize)]
struct SearchInfo {
    #[serde(default)]
    suggestion: Option<String>,
}

#[derive(Deserialize)]
struct ExtractResponse {
    #[serde(default)]
    query: ExtractQuery,
}

#[derive(Default, Deserialize)]
struct ExtractQuery {
    #[serde(default)]
    pages: HashMap<String, ExtractPage>,
}

#[derive(Deserialize)]
pub struct ExtractPage {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub extract: Option<String>,
    #[serde(default)]
    pub fullurl: Option<String>,
    #[serde(default)]
    pub missing: Option<String>,
}

fn build_client() -> Result<reqwest::blocking::Client, WikiError> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| WikiError::Unavailable)
}

fn fetch_json<T: DeserializeOwned>(
    client: &reqwest::blocking::Client,
    params: &[(&str, &str)],
) -> Result<T, WikiError> {
    for attempt in 0..3 {
        let response = client
            .get(API_URL)
            .query(params)
            .send()
            .map_err(|_| WikiError::Unavailable)?;
        let status = response.status();
        if status.is_success() {
            return response.json().map_err(|_| WikiError::Unavailable);
        }
        let retryable = status.as_u16() == 429 || status.as_u16() == 503;
        if !retryable || attempt == 2 {
            return Err(WikiError::Unavailable);
        }
        let wait_secs = response
            .headers()
            .get("Retry-After")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(1u64 << attempt)
            .clamp(1, 10);
        std::thread::sleep(Duration::from_secs(wait_secs));
    }
    Err(WikiError::Unavailable)
}

fn search_suggestion(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Result<Option<String>, WikiError> {
    let params = [
        ("action", "query"),
        ("list", "search"),
        ("srsearch", query),
        ("srlimit", "5"),
        ("srnamespace", "0"),
        ("format", "json"),
    ];
    let parsed: SearchResponse = fetch_json(client, &params)?;
    Ok(parsed.query.searchinfo.and_then(|info| info.suggestion))
}

fn generator_pages(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Result<Vec<ExtractPage>, WikiError> {
    let params = [
        ("action", "query"),
        ("generator", "search"),
        ("gsrsearch", query),
        ("gsrlimit", "5"),
        ("gsrnamespace", "0"),
        ("prop", "extracts|info"),
        ("exintro", "1"),
        ("explaintext", "1"),
        ("exlimit", "5"),
        ("inprop", "url"),
        ("redirects", "1"),
        ("format", "json"),
    ];
    let parsed: ExtractResponse = fetch_json(client, &params)?;
    let mut pages: Vec<ExtractPage> = parsed.query.pages.into_values().collect();
    pages.sort_by_key(|page| page.index.unwrap_or(u32::MAX));
    Ok(pages)
}

pub fn article_from_pages(pages: &[ExtractPage], query: &str) -> Option<WikiArticle> {
    let mut candidates: Vec<WikiArticle> = Vec::new();
    for page in pages {
        if page.missing.is_some() {
            continue;
        }
        let Some(title) = page.title.clone() else {
            continue;
        };
        let text = page.extract.clone().unwrap_or_default();
        if text.trim().is_empty() {
            continue;
        }
        let url = page
            .fullurl
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| wiki_url(&title));
        candidates.push(WikiArticle {
            title,
            url,
            sections: vec![WikiSection {
                heading: String::new(),
                text,
            }],
        });
    }

    let preferred: Vec<&WikiArticle> = candidates
        .iter()
        .filter(|entry| {
            if entry.title.ends_with("(значения)") {
                return false;
            }
            let text = entry
                .sections
                .first()
                .map(|section| section.text.trim())
                .unwrap_or("");
            let first_line = text.lines().next().unwrap_or("").trim();
            !(first_line == format!("{}:", entry.title) && text.contains("См. также"))
        })
        .collect();
    if preferred.is_empty() {
        return None;
    }

    let query_fingerprint = fingerprint(query);
    let query_tokens: Vec<&str> = query_fingerprint.split_whitespace().collect();
    let clean_len = |entry: &WikiArticle| {
        entry
            .sections
            .first()
            .map(|section| clean_wiki_text(&section.text).chars().count())
            .unwrap_or(0)
    };
    let mut scored: Vec<(i32, usize, &WikiArticle, usize)> = preferred
        .iter()
        .enumerate()
        .map(|(pos, entry)| {
            let title_fingerprint = fingerprint(&entry.title);
            let title_tokens: Vec<&str> = title_fingerprint.split_whitespace().collect();
            let overlap = query_tokens
                .iter()
                .filter(|t| title_tokens.contains(t))
                .count();
            let score = if !query_fingerprint.is_empty()
                && title_fingerprint == query_fingerprint
            {
                1000
            } else if !query_tokens.is_empty() && overlap == query_tokens.len() {
                500 + overlap as i32
            } else {
                overlap as i32 * 100
            };
            (score, pos, *entry, clean_len(entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    if let Some(best) = scored.first().filter(|entry| entry.0 >= 1000) {
        return Some((*best.2).clone());
    }
    if let Some(best) = scored
        .iter()
        .find(|entry| entry.0 >= 500 && entry.3 >= 120)
    {
        return Some((*best.2).clone());
    }
    if let Some(best) = scored.iter().find(|entry| entry.3 >= 120) {
        return Some((*best.2).clone());
    }
    scored
        .into_iter()
        .max_by_key(|entry| entry.3)
        .map(|entry| (*entry.2).clone())
}

#[derive(Clone)]
struct Candidate {
    section: usize,
    order: usize,
    heading: String,
    sentence: String,
    fingerprint: String,
    score: i32,
}

fn aspect_score(aspect: WikiAspect, heading_fp: &str, sentence_fp: &str) -> i32 {
    let mut score = 0;
    for keyword in aspect.keywords() {
        if heading_fp.contains(keyword) {
            score += 3;
        }
        if heading_fp.starts_with(keyword) {
            score += 5;
        }
        if sentence_fp.contains(keyword) {
            score += 1;
        }
    }
    score
}

fn budget(level: DetailLevel, expansions: usize) -> (usize, usize) {
    match level {
        DetailLevel::Brief => (380, 3),
        DetailLevel::Normal => (750, 5),
        DetailLevel::Detailed => (1600, 10),
        DetailLevel::Maximal => ((3400 + expansions * 700).min(5600), 20 + expansions * 6),
    }
}

fn try_add(
    selected: &mut Vec<Candidate>,
    candidate: &Candidate,
    covered: &[String],
    used_chars: &mut usize,
    char_budget: usize,
    sentence_budget: usize,
) -> bool {
    if selected.len() >= sentence_budget {
        return false;
    }
    if covered.contains(&candidate.fingerprint) {
        return false;
    }
    if selected
        .iter()
        .any(|entry| entry.fingerprint == candidate.fingerprint)
    {
        return false;
    }
    let length = candidate.sentence.chars().count();
    if !selected.is_empty() && *used_chars + length > char_budget {
        return false;
    }
    *used_chars += length;
    selected.push(candidate.clone());
    true
}

fn truncate_summary(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text;
    }
    let truncated: String = text.chars().take(limit).collect();
    let cut = truncated
        .rfind(' ')
        .filter(|index| *index > 0)
        .unwrap_or(truncated.len());
    format!("{}…", truncated[..cut].trim_end())
}

fn render_selected(selected: &[Candidate], request: &WikiRequest) -> String {
    if request.stepwise {
        let items = selected
            .iter()
            .enumerate()
            .map(|(i, candidate)| format!("{}. {}", i + 1, candidate.sentence))
            .collect::<Vec<String>>()
            .join("\n");
        return format!("\n{}", items);
    }

    if request.level >= DetailLevel::Detailed {
        let mut parts: Vec<String> = Vec::new();
        let mut i = 0;
        while i < selected.len() {
            let heading = selected[i].heading.clone();
            let mut sentences: Vec<String> = Vec::new();
            while i < selected.len() && selected[i].heading == heading {
                sentences.push(selected[i].sentence.clone());
                i += 1;
            }
            if heading.trim().is_empty() {
                parts.push(sentences.join(" "));
            } else {
                parts.push(format!("{}: {}", capitalize(&heading), sentences.join(" ")));
            }
        }
        return parts.join("\n\n");
    }

    selected
        .iter()
        .map(|candidate| candidate.sentence.clone())
        .collect::<Vec<String>>()
        .join(" ")
}

pub(crate) fn apply_style_words(text: &str, style: WikiStyle) -> String {
    let dict: &[(&str, &str)] = match style {
        WikiStyle::Simple | WikiStyle::Child | WikiStyle::Conversational => &[
            ("осуществляется", "происходит"),
            ("осуществляются", "происходят"),
            ("осуществляет", "делает"),
            ("осуществляют", "делают"),
            ("вследствие", "из-за"),
            ("однако", "но"),
            ("преобразование", "превращение"),
            ("преобразования", "превращения"),
            ("преобразует", "превращает"),
            ("преобразуют", "превращают"),
            ("сложный", "трудный"),
            ("сложная", "трудная"),
            ("сложное", "трудное"),
            ("сложные", "трудные"),
            ("сложно", "трудно"),
        ],
        WikiStyle::Slang => &[
            ("используется", "юзается"),
            ("применяется", "юзается"),
            ("находится", "сидит"),
            ("осуществляется", "происходит"),
            ("осуществляются", "происходят"),
        ],
        _ => return text.to_string(),
    };

    let mut out = String::new();
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            if !word.is_empty() {
                let lower = word.to_lowercase().replace('ё', "е");
                match dict.iter().find(|(name, _)| *name == lower) {
                    Some((_, replacement)) => {
                        if word
                            .chars()
                            .next()
                            .map(|ch| ch.is_uppercase())
                            .unwrap_or(false)
                        {
                            out.push_str(&capitalize(replacement));
                        } else {
                            out.push_str(replacement);
                        }
                    }
                    None => out.push_str(&word),
                }
                word.clear();
            }
            out.push(c);
        }
    }
    out
}

pub fn compose_summary(
    article: &WikiArticle,
    request: &WikiRequest,
    expansions: usize,
    covered: &[String],
) -> Result<WikiSummary, WikiMiss> {
    let (char_budget, sentence_budget) = budget(request.level, expansions);
    let covered_fp: Vec<String> = covered.iter().map(|text| fingerprint(text)).collect();

    let effective_aspect = if request.aspect != WikiAspect::General {
        request.aspect
    } else if matches!(
        request.style,
        WikiStyle::Conversational | WikiStyle::Humorous | WikiStyle::Slang
    ) {
        WikiAspect::Interesting
    } else {
        WikiAspect::General
    };
    let style_only =
        request.aspect == WikiAspect::General && effective_aspect != WikiAspect::General;

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut order = 0usize;
    let mut previous_heading_fp = String::new();
    let mut previous_sentence_count = 0usize;
    for (section_index, section) in article.sections.iter().enumerate() {
        let heading_fp = fingerprint(&section.heading);
        let section_sentences = split_sentences(&section.text);
        let section_sentence_count = section_sentences.len();
        let score_context = if previous_heading_fp.is_empty() || previous_sentence_count > 3 {
            heading_fp.clone()
        } else {
            format!("{} {}", previous_heading_fp, heading_fp)
        };
        if excluded_heading(&section.heading) {
            if !heading_fp.is_empty() {
                previous_heading_fp = heading_fp;
                previous_sentence_count = section_sentence_count;
            }
            continue;
        }
        for sentence in section_sentences {
            let current_order = order;
            order += 1;
            let sentence_fp = fingerprint(&sentence);
            if sentence_fp.is_empty() {
                continue;
            }
            let is_first = candidates.is_empty();
            if (sentence.chars().count() < 20 || sentence_fp.split_whitespace().count() < 4)
                && !is_first
            {
                continue;
            }
            let words: Vec<&str> = sentence.split_whitespace().collect();
            let capitalized = words
                .iter()
                .skip(1)
                .filter(|word| {
                    word.chars()
                        .next()
                        .map(|c| c.is_uppercase())
                        .unwrap_or(false)
                })
                .count();
            if words.len() >= 6 && capitalized * 100 > words.len() * 25 && !is_first {
                continue;
            }
            if request.style == WikiStyle::Child && sentence.chars().count() > 190 && !is_first {
                continue;
            }
            if request.style == WikiStyle::Child && !is_first {
                let total_chars: usize = words.iter().map(|word| word.chars().count()).sum();
                if total_chars * 2 > words.len() * 14 {
                    continue;
                }
            }
            candidates.push(Candidate {
                section: section_index,
                order: current_order,
                heading: section.heading.clone(),
                score: aspect_score(effective_aspect, &score_context, &sentence_fp),
                fingerprint: sentence_fp,
                sentence,
            });
        }
        if !heading_fp.is_empty() {
            previous_heading_fp = score_context;
            previous_sentence_count = section_sentence_count;
        }
    }

    if candidates.is_empty() {
        return Err(WikiMiss::Insufficient);
    }

    let mut selected: Vec<Candidate> = Vec::new();
    let mut used_chars = 0usize;

    let mut aspect_done = false;
    if effective_aspect != WikiAspect::General {
        let pool_all: Vec<&Candidate> = candidates.iter().filter(|entry| entry.score > 0).collect();
        if pool_all.is_empty() && !style_only {
            return Err(WikiMiss::Insufficient);
        }
        if !pool_all.is_empty() {
            if let Some(first) = candidates.first() {
                try_add(
                    &mut selected,
                    first,
                    &covered_fp,
                    &mut used_chars,
                    char_budget,
                    sentence_budget,
                );
            }
            if request.simple || request.style == WikiStyle::Child {
                for candidate in candidates.iter().filter(|entry| entry.section == 0) {
                    try_add(
                        &mut selected,
                        candidate,
                        &covered_fp,
                        &mut used_chars,
                        char_budget,
                        sentence_budget,
                    );
                }
            }
            let mut pool: Vec<&Candidate> = pool_all
                .iter()
                .filter(|entry| !covered_fp.contains(&entry.fingerprint))
                .copied()
                .collect();
            pool.sort_by(|a, b| {
                b.score.cmp(&a.score).then_with(|| {
                    if request.simple {
                        a.sentence.chars().count().cmp(&b.sentence.chars().count())
                    } else {
                        a.order.cmp(&b.order)
                    }
                })
            });
            for candidate in pool {
                try_add(
                    &mut selected,
                    candidate,
                    &covered_fp,
                    &mut used_chars,
                    char_budget,
                    sentence_budget,
                );
            }
            if selected.is_empty() {
                if !style_only {
                    return Err(WikiMiss::NoMore);
                }
            } else if !selected.iter().any(|entry| entry.score > 0) {
                if style_only {
                    selected.clear();
                    used_chars = 0;
                } else {
                    return Err(WikiMiss::Insufficient);
                }
            } else {
                selected.sort_by_key(|entry| (entry.section, entry.order));
                aspect_done = true;
            }
        }
    }
    if !aspect_done {
        let intro_limit = match request.level {
            DetailLevel::Brief => 3,
            DetailLevel::Normal => 5,
            DetailLevel::Detailed => 3,
            DetailLevel::Maximal => 4,
        };
        let per_section = match request.level {
            DetailLevel::Brief => 0,
            DetailLevel::Normal => 1,
            DetailLevel::Detailed => 2,
            DetailLevel::Maximal => 2 + expansions.min(3),
        };
        for pass in 0..2 {
            if pass == 1
                && (!(request.simple || request.style == WikiStyle::Child) || selected.len() >= 2)
            {
                break;
            }
            let mut counts = vec![0usize; article.sections.len().max(1)];
            for entry in &selected {
                if entry.section < counts.len() {
                    counts[entry.section] += 1;
                }
            }
            for candidate in &candidates {
                if selected.len() >= sentence_budget {
                    break;
                }
                let limit = if candidate.section == 0 {
                    intro_limit
                } else {
                    per_section
                };
                if limit == 0 || counts[candidate.section] >= limit {
                    continue;
                }
                if pass == 0
                    && (request.simple || request.style == WikiStyle::Child)
                    && !selected.is_empty()
                    && candidate.sentence.chars().count() > 230
                {
                    continue;
                }
                if try_add(
                    &mut selected,
                    candidate,
                    &covered_fp,
                    &mut used_chars,
                    char_budget,
                    sentence_budget,
                ) {
                    counts[candidate.section] += 1;
                }
            }
        }
        if selected.is_empty() {
            return Err(WikiMiss::NoMore);
        }
    }

    let rendered = render_selected(&selected, request);
    let rendered = apply_style_words(&rendered, request.style);
    let summary = truncate_summary(rendered, char_budget + 180);
    Ok(WikiSummary {
        title: article.title.clone(),
        summary,
        url: article.url.clone(),
        selected: selected
            .iter()
            .map(|entry| entry.sentence.clone())
            .collect(),
    })
}

pub fn fetch_intro(query: &str) -> Result<Option<WikiArticle>, WikiError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(None);
    }

    if let Some(article) = cached_article(query, false, INTRO_CACHE_MAX_AGE) {
        return Ok(Some(article));
    }

    let client = build_client()?;
    let pages = generator_pages(&client, query)?;
    if let Some(article) = article_from_pages(&pages, query) {
        store_article_cache(query, &article, false);
        return Ok(Some(article));
    }

    let suggestion = search_suggestion(&client, query).unwrap_or_default();
    if let Some(suggested) = suggestion {
        let suggested = suggested.trim().to_string();
        if !suggested.is_empty() && suggested != query {
            let suggested_pages = generator_pages(&client, &suggested)?;
            if let Some(article) = article_from_pages(&suggested_pages, &suggested) {
                store_article_cache(&suggested, &article, false);
                store_article_cache(query, &article, false);
                return Ok(Some(article));
            }
        }
    }

    Ok(None)
}

pub fn fetch_full(title: &str) -> Result<Option<WikiArticle>, WikiError> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(None);
    }

    if let Some(article) = cached_article(title, true, FULL_CACHE_MAX_AGE) {
        return Ok(Some(article));
    }

    let client = build_client()?;
    let params = [
        ("action", "query"),
        ("prop", "extracts|info"),
        ("titles", title),
        ("explaintext", "1"),
        ("exsectionformat", "plain"),
        ("inprop", "url"),
        ("redirects", "1"),
        ("format", "json"),
    ];
    let parsed: ExtractResponse = fetch_json(&client, &params)?;
    for page in parsed.query.pages.values() {
        if page.missing.is_some() {
            continue;
        }
        let Some(page_title) = page.title.clone() else {
            continue;
        };
        let text = page.extract.clone().unwrap_or_default();
        if text.trim().is_empty() {
            continue;
        }
        let sections = parse_sections(&text);
        if sections.is_empty() {
            continue;
        }
        let url = page
            .fullurl
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| wiki_url(&page_title));
        let article = WikiArticle {
            title: page_title,
            url,
            sections,
        };
        store_article_cache(title, &article, true);
        store_article_cache(&article.title.clone(), &article, true);
        return Ok(Some(article));
    }

    Ok(None)
}
