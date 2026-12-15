use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::State;
use whyed_code::models::small::wiki_query::{explicit_web_query, explicit_wiki_query};
use whyed_code::models::small::SmallModel;

const SEARCH_DISABLED_TEXT: &str = "Поиск отключен. Включите кнопку «Поиск» под полем ввода и повторите запрос.";

#[derive(Clone, Serialize)]
struct ChatAction {
    label: String,
    sublabel: String,
    icon: String,
    url: String,
}

#[derive(Clone, Serialize)]
struct ChatResponse {
    id: String,
    response: String,
    intent: Option<String>,
    action: Option<ChatAction>,
}

#[derive(Clone, Serialize)]
struct Greeting {
    name: Option<String>,
    project: String,
    text: String,
}

struct AppState {
    model: Arc<Mutex<SmallModel>>,
    youtube_active: Arc<Mutex<bool>>,
}

fn now_id() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

fn first_url(text: &str) -> Option<String> {
    let start = text.find("https://")?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == ')' || c == ']')
        .unwrap_or(rest.len());
    let url = rest[..end]
        .trim_end_matches(['.', ',', ';', ':'])
        .to_string();
    if url.len() > 8 {
        Some(url)
    } else {
        None
    }
}

fn action_from_response(text: &str) -> Option<ChatAction> {
    let url = first_url(text)?;
    let (label, icon) = if url.contains("wikipedia.org") {
        ("Википедия", "book")
    } else if url.contains("youtube.com") || url.contains("youtu.be") {
        ("YouTube", "play")
    } else {
        ("Источник", "globe")
    };
    Some(ChatAction {
        label: label.to_string(),
        sublabel: url.clone(),
        icon: icon.to_string(),
        url,
    })
}

fn clean_search_text(text: &str) -> String {
    let mut cleaned = text
        .trim()
        .trim_start_matches([':', '-', '—', ',', ';'])
        .trim()
        .to_string();
    loop {
        let mut changed = false;
        for prefix in ["на ", "по ", "про "] {
            if let Some(rest) = cleaned.strip_prefix(prefix) {
                cleaned = rest
                    .trim()
                    .trim_start_matches([':', '-', '—', ',', ';'])
                    .trim()
                    .to_string();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for tail in [" пожалуйста", " быстро", " сейчас"] {
        if let Some(stripped) = cleaned.strip_suffix(tail) {
            cleaned = stripped.trim_end().to_string();
        }
    }
    cleaned
        .trim_matches(|c: char| matches!(c, '?' | '!' | '.' | ','))
        .trim()
        .to_string()
}

fn site_query(lower: &str, markers: &[&str]) -> Option<String> {
    for marker in markers {
        if let Some(position) = lower.find(marker) {
            let after = clean_search_text(&lower[position + marker.len()..]);
            if !after.is_empty() {
                let bad = ["е", "а", "у", "ю", "ем", "ах"];
                if bad.contains(&after.as_str()) {
                    continue;
                }
                return Some(after);
            }
            let skip = [
                "открой",
                "откройте",
                "включи",
                "включите",
                "поставь",
                "поставьте",
                "играй",
                "найди",
                "поищи",
                "запусти",
                "запустите",
                "перейди",
                "покажи",
                "послушай",
                "послушаем",
                "на",
                "по",
                "про",
                "search",
                "find",
            ];
            let words: Vec<String> = lower[..position]
                .split_whitespace()
                .map(|word| {
                    word.trim_matches(|c: char| !c.is_alphanumeric())
                        .to_string()
                })
                .filter(|word| !word.is_empty() && !skip.contains(&word.as_str()))
                .collect();
            return Some(clean_search_text(&words.join(" ")));
        }
    }
    None
}

fn youtube_search_url(query: &str) -> String {
    format!(
        "https://www.youtube.com/results?search_query={}",
        url_encode(query)
    )
}

fn youtube_video_id(html: &str) -> Option<String> {
    let mut from = 0usize;
    while let Some(relative) = html[from..].find("watch?v=") {
        let start = from + relative + "watch?v=".len();
        let id: String = html[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        from = start + id.len();
        if id.chars().count() == 11 {
            return Some(id);
        }
    }
    None
}

fn resolve_first_youtube_video(query: &str) -> Option<String> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36")
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let html = client
        .get(youtube_search_url(query))
        .header("Accept-Language", "ru-RU,ru;q=0.9")
        .send()
        .ok()?
        .text()
        .ok()?;
    let id = youtube_video_id(&html)?;
    Some(format!("https://www.youtube.com/watch?v={}", id))
}

fn message_words(message: &str) -> Vec<String> {
    message
        .to_lowercase()
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn youtube_explicit_query(message: &str) -> Option<String> {
    let lower = message.to_lowercase();
    if !lower.contains("ютуб") && !lower.contains("youtube") {
        return None;
    }
    let verbs = [
        "открой",
        "откройте",
        "включи",
        "включите",
        "поставь",
        "поставьте",
        "играй",
        "найди",
        "поищи",
        "запусти",
        "запустите",
        "покажи",
        "слушай",
        "послушай",
        "послушаем",
        "перейди",
    ];
    let words = message_words(&lower);
    if !words.iter().any(|word| verbs.contains(&word.as_str())) {
        return None;
    }
    site_query(&lower, &["ютубе", "ютуба", "ютуб", "youtube"])
}

fn play_verb_query(message: &str) -> Option<String> {
    let lower = message.to_lowercase();
    let trimmed = lower.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let first = parts
        .next()?
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_string();
    let verbs = [
        "включи",
        "включите",
        "поставь",
        "поставьте",
        "играй",
        "сыграй",
        "слушай",
        "послушай",
        "послушаем",
        "давай",
    ];
    if !verbs.contains(&first.as_str()) {
        return None;
    }
    let mut rest = clean_search_text(parts.next().unwrap_or(""));
    loop {
        let mut changed = false;
        for verb in verbs {
            if let Some(stripped) = rest.strip_prefix(&format!("{} ", verb)) {
                rest = clean_search_text(stripped);
                changed = true;
            }
        }
        for marker in ["ютубе", "ютуба", "ютуб", "youtube"] {
            if rest == marker {
                rest = String::new();
                changed = true;
            } else if let Some(stripped) = rest.strip_suffix(&format!(" {}", marker)) {
                rest = clean_search_text(stripped);
                changed = true;
            } else if let Some(stripped) = rest.strip_prefix(&format!("{} ", marker)) {
                rest = clean_search_text(stripped);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let rest_first = rest.split_whitespace().next().unwrap_or("");
    if matches!(
        rest_first,
        "поболтаем"
            | "поговорим"
            | "пообщаемся"
            | "поиграем"
            | "сыграем"
            | "играть"
            | "спать"
            | "есть"
    ) {
        return None;
    }
    Some(rest)
}

fn bare_youtube_query(message: &str) -> Option<String> {
    let trimmed = message
        .trim()
        .trim_matches(|c: char| matches!(c, '?' | '!' | '.'));
    if trimmed.is_empty() || trimmed.contains('?') {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let words = message_words(&lower);
    if words.is_empty() || words.len() > 6 {
        return None;
    }
    let stop = [
        "привет",
        "здравствуй",
        "здравствуйте",
        "спасибо",
        "пока",
        "хорошо",
        "ладно",
        "да",
        "нет",
        "ага",
        "угу",
        "ок",
        "конечно",
        "понятно",
        "как",
        "что",
        "кто",
        "где",
        "когда",
        "почему",
        "зачем",
        "сколько",
        "какой",
        "какая",
        "какие",
        "какое",
        "который",
        "расскажи",
        "я",
        "меня",
        "мне",
        "мой",
        "моя",
        "ты",
        "тебе",
        "тебя",
        "мы",
        "вы",
        "нравится",
        "люблю",
        "зовут",
        "планирую",
        "увлекаюсь",
        "запомни",
        "живу",
        "работаю",
        "учусь",
        "хочу",
        "давай",
        "надо",
        "нужно",
        "буду",
        "собираюсь",
        "поболтаем",
        "поговорим",
        "пообщаемся",
        "поиграем",
        "сыграем",
        "играем",
    ];
    if words.iter().any(|word| stop.contains(&word.as_str())) {
        return None;
    }
    if trimmed.chars().any(|c| c.is_ascii_digit())
        && trimmed.chars().any(|c| "+-*/=".contains(c))
    {
        return None;
    }
    Some(clean_search_text(&lower))
}

fn open_action(message: &str) -> Option<ChatAction> {
    let lower = message.to_lowercase();
    let trimmed = lower.trim().to_string();
    let verbs = [
        "открой", "откройте", "включи", "включите", "запусти", "запустите", "перейди", "покажи",
    ];
    let has_verb = verbs.iter().any(|verb| {
        trimmed.starts_with(verb)
            || trimmed
                .split_whitespace()
                .any(|word| word.trim_matches(|c: char| !c.is_alphanumeric()) == *verb)
    });
    if !has_verb && !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return None;
    }
    if let Some(url) = first_url(&trimmed) {
        return Some(ChatAction {
            label: "Открываю ссылку".to_string(),
            sublabel: url.clone(),
            icon: "globe".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(&trimmed, &["ютубе", "ютуба", "ютуб", "youtube"]) {
        let url = if query.is_empty() {
            "https://www.youtube.com".to_string()
        } else {
            format!(
                "https://www.youtube.com/results?search_query={}",
                url_encode(&query)
            )
        };
        return Some(ChatAction {
            label: "Открываю YouTube".to_string(),
            sublabel: url.clone(),
            icon: "play".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(
        &trimmed,
        &["википедию", "википедии", "википедия", "wikipedia", "вики"],
    ) {
        let url = if query.is_empty() {
            "https://ru.wikipedia.org".to_string()
        } else {
            format!(
                "https://ru.wikipedia.org/w/index.php?search={}",
                url_encode(&query)
            )
        };
        return Some(ChatAction {
            label: "Открываю Википедию".to_string(),
            sublabel: url.clone(),
            icon: "book".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(&trimmed, &["гугл", "google"]) {
        let url = if query.is_empty() {
            "https://www.google.com".to_string()
        } else {
            format!("https://www.google.com/search?q={}", url_encode(&query))
        };
        return Some(ChatAction {
            label: "Открываю Google".to_string(),
            sublabel: url.clone(),
            icon: "globe".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(&trimmed, &["яндекс", "yandex"]) {
        let url = if query.is_empty() {
            "https://ya.ru".to_string()
        } else {
            format!("https://ya.ru/search/?text={}", url_encode(&query))
        };
        return Some(ChatAction {
            label: "Открываю Яндекс".to_string(),
            sublabel: url.clone(),
            icon: "globe".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(&trimmed, &["github", "гитхаб", "гитхабе"]) {
        let url = if query.is_empty() {
            "https://github.com".to_string()
        } else {
            format!("https://github.com/search?q={}", url_encode(&query))
        };
        return Some(ChatAction {
            label: "Открываю GitHub".to_string(),
            sublabel: url.clone(),
            icon: "code".to_string(),
            url,
        });
    }
    if let Some(query) = site_query(&trimmed, &["твич", "twitch"]) {
        let url = if query.is_empty() {
            "https://www.twitch.tv".to_string()
        } else {
            format!(
                "https://www.twitch.tv/search?term={}",
                url_encode(&query)
            )
        };
        return Some(ChatAction {
            label: "Открываю Twitch".to_string(),
            sublabel: url.clone(),
            icon: "play".to_string(),
            url,
        });
    }
    None
}

fn make_response(
    response: String,
    intent: Option<String>,
    action: Option<ChatAction>,
) -> ChatResponse {
    ChatResponse {
        id: now_id(),
        response,
        intent,
        action,
    }
}

fn search_disabled_response() -> ChatResponse {
    make_response(
        SEARCH_DISABLED_TEXT.to_string(),
        Some("search_disabled".to_string()),
        None,
    )
}

fn youtube_open_response(
    query: &str,
    resolver: &dyn Fn(&str) -> Option<String>,
    youtube_active: &mut bool,
) -> ChatResponse {
    *youtube_active = true;
    let query = query.trim();
    if query.is_empty() {
        let url = "https://www.youtube.com".to_string();
        return make_response(
            "Открываю YouTube.".to_string(),
            Some("open".to_string()),
            Some(ChatAction {
                label: "Открываю YouTube".to_string(),
                sublabel: url.clone(),
                icon: "play".to_string(),
                url,
            }),
        );
    }
    let url = resolver(query).unwrap_or_else(|| youtube_search_url(query));
    let is_video = url.contains("/watch?v=");
    let label = if is_video {
        "Включаю YouTube"
    } else {
        "Открываю YouTube"
    }
    .to_string();
    let response = if is_video {
        format!("Включаю: {}", query)
    } else {
        format!("Открываю поиск на YouTube: {}", query)
    };
    make_response(
        response,
        Some("open".to_string()),
        Some(ChatAction {
            label,
            sublabel: url.clone(),
            icon: "play".to_string(),
            url,
        }),
    )
}

fn handle(
    model: &mut SmallModel,
    message: &str,
    search_enabled: bool,
    youtube_active: &mut bool,
) -> ChatResponse {
    let resolver = |query: &str| resolve_first_youtube_video(query);
    handle_with_resolver(
        model,
        message,
        search_enabled,
        youtube_active,
        &resolver,
    )
}

fn handle_with_resolver(
    model: &mut SmallModel,
    message: &str,
    search_enabled: bool,
    youtube_active: &mut bool,
    resolver: &dyn Fn(&str) -> Option<String>,
) -> ChatResponse {
    model.set_search_enabled(search_enabled);
    let input = message.trim();
    if input.is_empty() {
        return make_response(
            "Напишите что-нибудь, и мы продолжим.".to_string(),
            None,
            None,
        );
    }
    let mut parts = input.splitn(2, char::is_whitespace);
    let command = parts.next().unwrap_or("");
    let argument = parts.next().unwrap_or("").trim();
    match command.to_lowercase().as_str() {
        "/help" | "/помощь" => make_response(
            "Команды: /help — справка, /clear — очистить экран, /memory — показать, что я о вас помню, /forget — забыть всё о вас, /forget <факт> — забыть один факт, /wiki <запрос> — поискать в Википедии и пересказать с нужной подробностью и стилем, /search <запрос> — поискать в интернете через DuckDuckGo, /context — показать окно контекста, /хорошо — научить меня этой фразе после удачного ответа, /плохо — отметить неудачный ответ, /learn — что я выучила, /learn reset — сбросить выученное, /explain — как я пришла к последнему ответу по графу знаний, /graph — состояние графа знаний, /fs — файлы проекта в песочнице, /sys — системные команды Windows, /shell — безопасные shell-команды, /gen rust <запрос> — сгенерировать код на Rust по шаблону, /yes и /no — подтвердить или отменить опасное действие, /exit — выход. Всё остальное можно просто писать мне, как человеку.".to_string(),
            Some("help".to_string()),
            None,
        ),
        "/memory" | "/память" => {
            *youtube_active = false;
            make_response(
                model.memory_report(),
                Some("memory".to_string()),
                None,
            )
        }
        "/context" | "/контекст" => {
            *youtube_active = false;
            make_response(
                model.context_report(),
                Some("context".to_string()),
                None,
            )
        }
        "/explain" | "/объясни" => {
            *youtube_active = false;
            make_response(
                model.explain_last(),
                Some("explain".to_string()),
                None,
            )
        }
        "/graph" | "/граф" => {
            *youtube_active = false;
            make_response(
                model.graph_report(),
                Some("graph".to_string()),
                None,
            )
        }
        "/fs" | "/файлы" => {
            *youtube_active = false;
            make_response(
                model.fs_command(argument),
                Some("fs".to_string()),
                None,
            )
        }
        "/sys" | "/система" => {
            *youtube_active = false;
            make_response(
                model.sys_command(argument),
                Some("sys".to_string()),
                None,
            )
        }
        "/shell" | "/шелл" => {
            *youtube_active = false;
            make_response(
                model.shell_command(argument),
                Some("shell".to_string()),
                None,
            )
        }
        "/gen" | "/код" => {
            *youtube_active = false;
            make_response(
                model.gen_command(argument),
                Some("gen".to_string()),
                None,
            )
        }
        "/yes" | "/да" => {
            *youtube_active = false;
            make_response(
                model.confirm_pending(),
                Some("confirm".to_string()),
                None,
            )
        }
        "/no" | "/нет" => {
            *youtube_active = false;
            make_response(
                model.cancel_pending(),
                Some("cancel".to_string()),
                None,
            )
        }
        "/search" | "/поиск" => {
            if !search_enabled {
                return search_disabled_response();
            }
            *youtube_active = false;
            let response = model.web_search(argument);
            let action = action_from_response(&response);
            make_response(response, Some("web_search".to_string()), action)
        }
        "/wiki" | "/вики" => {
            if !search_enabled {
                return search_disabled_response();
            }
            *youtube_active = false;
            let response = model.wiki_search(argument);
            let action = action_from_response(&response);
            make_response(response, Some("wiki".to_string()), action)
        }
        "/forget" | "/забудь" => {
            *youtube_active = false;
            let response = if argument.is_empty() {
                model.forget_all()
            } else {
                model.forget_one(argument)
            };
            make_response(response, Some("forget".to_string()), None)
        }
        "/хорошо" | "/good" | "/молодец" => make_response(
            model.rate_last(true),
            Some("feedback".to_string()),
            None,
        ),
        "/плохо" | "/bad" => make_response(
            model.rate_last(false),
            Some("feedback".to_string()),
            None,
        ),
        "/learn" | "/учиться" | "/обучение" => {
            if argument == "reset" || argument == "сброс" {
                let removed = model.reset_learning();
                make_response(
                    format!("Сбросила все выученные примеры: {}", removed),
                    Some("learning".to_string()),
                    None,
                )
            } else {
                make_response(
                    model.learning_report(),
                    Some("learning".to_string()),
                    None,
                )
            }
        }
        "/learning_reset" | "/сброс_обучения" => {
            let removed = model.reset_learning();
            make_response(
                format!("Сбросила все выученные примеры: {}", removed),
                Some("learning".to_string()),
                None,
            )
        }
        "/clear" | "/очистить" => {
            model.reset_conversation();
            *youtube_active = false;
            make_response(
                "Экран очищен.".to_string(),
                Some("clear".to_string()),
                None,
            )
        }
        "/exit" | "/quit" | "/выход" => make_response(
            "До встречи! Буду ждать вас снова.".to_string(),
            Some("exit".to_string()),
            None,
        ),
        _ => {
            let words = message_words(input);
            if let Some(first) = words.first() {
                if ["стоп", "хватит", "выключи", "выключите"]
                    .contains(&first.as_str())
                {
                    *youtube_active = false;
                    return make_response(
                        "Поняла, больше не включаю.".to_string(),
                        Some("stop_youtube".to_string()),
                        None,
                    );
                }
            }
            if let Some(query) = youtube_explicit_query(input) {
                return youtube_open_response(&query, resolver, youtube_active);
            }
            if *youtube_active {
                if let Some(query) = play_verb_query(input) {
                    if query.is_empty() {
                        return make_response(
                            "Что включить? Напишите название трека или видео."
                                .to_string(),
                            Some("open".to_string()),
                            None,
                        );
                    }
                    return youtube_open_response(&query, resolver, youtube_active);
                }
                if let Some(query) = bare_youtube_query(input) {
                    return youtube_open_response(&query, resolver, youtube_active);
                }
            }
            if !search_enabled
                && (explicit_web_query(input).is_some()
                    || explicit_wiki_query(input).is_some())
            {
                return search_disabled_response();
            }
            if let Some(action) = open_action(input) {
                *youtube_active = false;
                let response = format!("Открываю: {}", action.url);
                return make_response(response, Some("open".to_string()), Some(action));
            }
            let response = model.reply(input);
            let action = action_from_response(&response);
            let intent = if response.contains("ru.wikipedia.org") {
                Some("wiki".to_string())
            } else if action.is_some() {
                Some("web_search".to_string())
            } else {
                None
            };
            make_response(response, intent, action)
        }
    }
}

fn project_name() -> String {
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string())
}

#[tauri::command]
async fn chat(
    state: State<'_, AppState>,
    message: String,
    search_enabled: bool,
) -> Result<ChatResponse, String> {
    let model = state.model.clone();
    let youtube_active = state.youtube_active.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut model = model
            .lock()
            .map_err(|_| "model lock poisoned".to_string())?;
        let mut youtube_active = youtube_active
            .lock()
            .map_err(|_| "model lock poisoned".to_string())?;
        Ok::<ChatResponse, String>(handle(
            &mut model,
            &message,
            search_enabled,
            &mut youtube_active,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn wiki_search(
    state: State<'_, AppState>,
    query: String,
    search_enabled: bool,
) -> Result<ChatResponse, String> {
    let model = state.model.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut model = model
            .lock()
            .map_err(|_| "model lock poisoned".to_string())?;
        model.set_search_enabled(search_enabled);
        if !search_enabled {
            return Ok::<ChatResponse, String>(search_disabled_response());
        }
        let response = model.wiki_search(&query);
        let action = action_from_response(&response);
        Ok::<ChatResponse, String>(make_response(
            response,
            Some("wiki".to_string()),
            action,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn web_search(
    state: State<'_, AppState>,
    query: String,
    search_enabled: bool,
) -> Result<ChatResponse, String> {
    let model = state.model.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut model = model
            .lock()
            .map_err(|_| "model lock poisoned".to_string())?;
        model.set_search_enabled(search_enabled);
        if !search_enabled {
            return Ok::<ChatResponse, String>(search_disabled_response());
        }
        let response = model.web_search(&query);
        let action = action_from_response(&response);
        Ok::<ChatResponse, String>(make_response(
            response,
            Some("web_search".to_string()),
            action,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn memory_report(state: State<'_, AppState>) -> Result<String, String> {
    let model = state
        .model
        .lock()
        .map_err(|_| "model lock poisoned".to_string())?;
    Ok(model.memory_report())
}

#[tauri::command]
fn context_report(state: State<'_, AppState>) -> Result<String, String> {
    let model = state
        .model
        .lock()
        .map_err(|_| "model lock poisoned".to_string())?;
    Ok(model.context_report())
}

#[tauri::command]
fn forget_all(state: State<'_, AppState>) -> Result<String, String> {
    let mut model = state
        .model
        .lock()
        .map_err(|_| "model lock poisoned".to_string())?;
    Ok(model.forget_all())
}

#[tauri::command]
fn forget_one(state: State<'_, AppState>, argument: String) -> Result<String, String> {
    let mut model = state
        .model
        .lock()
        .map_err(|_| "model lock poisoned".to_string())?;
    Ok(model.forget_one(&argument))
}

#[tauri::command]
fn greeting(state: State<'_, AppState>) -> Result<Greeting, String> {
    let model = state
        .model
        .lock()
        .map_err(|_| "model lock poisoned".to_string())?;
    let name = model.user_name();
    let project = project_name();
    let text = match &name {
        Some(name) => format!(
            "Здравствуйте, {}! Я Whyed, ваша напарница по проекту «{}». Я помню вас с прошлых разговоров и очень рада новой встрече. Напишите мне что-нибудь, и мы продолжим. Список команд: /help.",
            name, project
        ),
        None => format!(
            "Здравствуйте! Я Whyed, ваша напарница по проекту «{}». Напишите мне что-нибудь, и мы начнём. Список команд: /help.",
            project
        ),
    };
    Ok(Greeting { name, project, text })
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("only http and https urls are allowed".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            model: Arc::new(Mutex::new(SmallModel::trained())),
            youtube_active: Arc::new(Mutex::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            greeting,
            chat,
            wiki_search,
            web_search,
            memory_report,
            context_report,
            forget_all,
            forget_one,
            open_external
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> SmallModel {
        SmallModel::trained_with_memory(
            whyed_code::models::memory::UserMemory::default(),
        )
    }

    #[test]
    fn open_youtube_search_query() {
        let action = open_action("открой на ютубе loose themes").unwrap();
        assert_eq!(action.label, "Открываю YouTube");
        assert!(action.url.contains("youtube.com/results?search_query=loose%20themes"));
    }

    #[test]
    fn open_youtube_without_query() {
        let action = open_action("открой ютуб").unwrap();
        assert_eq!(action.url, "https://www.youtube.com");
    }

    #[test]
    fn open_wikipedia_search_query() {
        let action = open_action("открой википедию кошки").unwrap();
        assert!(action.url.contains("ru.wikipedia.org/w/index.php?search="));
        assert!(action.url.contains("%D0%BA%D0%BE%D1%88%D0%BA%D0%B8"));
    }

    #[test]
    fn plain_message_is_not_open_action() {
        assert!(open_action("расскажи про кошек").is_none());
    }

    #[test]
    fn first_url_is_extracted() {
        assert_eq!(
            first_url("смотри https://example.com/a, потом").as_deref(),
            Some("https://example.com/a")
        );
    }

    #[test]
    fn handle_help_command() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle(&mut model, "/help", true, &mut youtube_active);
        assert_eq!(response.intent.as_deref(), Some("help"));
        assert!(response.response.contains("/wiki"));
    }

    #[test]
    fn handle_clear_and_exit_commands() {
        let mut model = model();
        let mut youtube_active = false;
        assert_eq!(
            handle(&mut model, "/clear", true, &mut youtube_active)
                .intent
                .as_deref(),
            Some("clear")
        );
        assert_eq!(
            handle(&mut model, "/exit", true, &mut youtube_active)
                .intent
                .as_deref(),
            Some("exit")
        );
    }

    #[test]
    fn handle_search_without_query_asks_for_query() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle(&mut model, "/search", true, &mut youtube_active);
        assert_eq!(response.intent.as_deref(), Some("web_search"));
        assert!(!response.response.is_empty());
    }

    #[test]
    fn handle_wiki_without_query_asks_for_query() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle(&mut model, "/wiki", true, &mut youtube_active);
        assert_eq!(response.intent.as_deref(), Some("wiki"));
        assert!(!response.response.is_empty());
    }

    #[test]
    fn handle_calculator_and_memory() {
        let mut model = model();
        let mut youtube_active = false;
        let calc = handle(
            &mut model,
            "посчитай 12*(3+4)",
            false,
            &mut youtube_active,
        );
        assert!(calc.response.contains("84"));
        let _ = handle(
            &mut model,
            "меня зовут Аня, мне 25 лет",
            false,
            &mut youtube_active,
        );
        let report = handle(&mut model, "/memory", false, &mut youtube_active);
        assert!(report.response.contains("Аня"));
        assert!(report.response.contains("25"));
    }

    #[test]
    fn handle_local_time() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle(
            &mut model,
            "который час?",
            false,
            &mut youtube_active,
        );
        assert!(response.response.contains(':'));
    }

    #[test]
    fn disabled_search_blocks_wiki_command() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle(
            &mut model,
            "/wiki кошки",
            false,
            &mut youtube_active,
        );
        assert_eq!(response.intent.as_deref(), Some("search_disabled"));
        assert!(response.action.is_none());
    }

    #[test]
    fn disabled_search_blocks_explicit_wiki_phrase() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "найди в википедии кошек",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_eq!(response.intent.as_deref(), Some("search_disabled"));
    }

    #[test]
    fn disabled_search_blocks_web_phrase_with_typo() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "Найди в инетернете что такое дискорд.",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_eq!(response.intent.as_deref(), Some("search_disabled"));
    }

    #[test]
    fn disabled_search_creation_question_about_rust_is_not_age_bot() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "Когда создали rust?",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert!(!response.response.contains("я родилась"));
        assert!(response.response.to_lowercase().contains("rust"));
    }

    #[test]
    fn disabled_search_does_not_search_what_is() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "что такое дискорд",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_ne!(response.intent.as_deref(), Some("wiki"));
        assert_ne!(response.intent.as_deref(), Some("web_search"));
        assert!(!response.response.contains("Дискордия"));
        assert!(!response.response.contains("http"));
    }

    #[test]
    fn youtube_video_id_is_parsed() {
        let html = r#"<a href="/shorts/abc123XYZ-_">short</a><a href="/watch?v=dQw4w9WgXcQ&amp;t=1">video</a><a href="/watch?v=dQw4w9WgXcQ">again</a>"#;
        assert_eq!(youtube_video_id(html).as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("no links"), None);
        assert_eq!(youtube_video_id("watch?v=short"), None);
    }

    #[test]
    fn youtube_open_with_comma_query_resolves_video() {
        let mut model = model();
        let mut youtube_active = false;
        let resolver = |query: &str| {
            assert_eq!(query, "трек фонари");
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string())
        };
        let response = handle_with_resolver(
            &mut model,
            "Открой ютуб, трек фонари",
            false,
            &mut youtube_active,
            &resolver,
        );
        assert_eq!(response.intent.as_deref(), Some("open"));
        assert!(youtube_active);
        let action = response.action.unwrap();
        assert_eq!(action.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(action.label, "Включаю YouTube");
    }

    #[test]
    fn youtube_open_without_query_opens_home_page() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "открой ютуб",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert!(youtube_active);
        assert_eq!(
            response.action.unwrap().url,
            "https://www.youtube.com"
        );
    }

    #[test]
    fn youtube_context_bare_title_plays_video() {
        let mut model = model();
        let mut youtube_active = true;
        let resolver = |query: &str| {
            assert_eq!(query, "трек фонари");
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string())
        };
        let response = handle_with_resolver(
            &mut model,
            "Трек фонари",
            false,
            &mut youtube_active,
            &resolver,
        );
        assert_eq!(response.intent.as_deref(), Some("open"));
        assert_eq!(
            response.action.unwrap().url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn youtube_context_play_verb_plays_video() {
        let mut model = model();
        let mut youtube_active = true;
        let resolver = |query: &str| {
            assert_eq!(query, "трек фонари");
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string())
        };
        let response = handle_with_resolver(
            &mut model,
            "включи трек фонари",
            false,
            &mut youtube_active,
            &resolver,
        );
        assert_eq!(response.intent.as_deref(), Some("open"));
        assert!(response.action.unwrap().url.contains("/watch?v="));
    }

    #[test]
    fn youtube_context_play_without_title_asks() {
        let mut model = model();
        let mut youtube_active = true;
        let response = handle_with_resolver(
            &mut model,
            "включи",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_eq!(response.intent.as_deref(), Some("open"));
        assert!(response.action.is_none());
        assert!(response.response.contains("Что включить"));
        assert!(youtube_active);
    }

    #[test]
    fn bare_title_without_youtube_context_does_not_play() {
        let mut model = model();
        let mut youtube_active = false;
        let response = handle_with_resolver(
            &mut model,
            "Трек фонари",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_ne!(response.intent.as_deref(), Some("open"));
    }

    #[test]
    fn memory_statement_in_youtube_context_is_not_played() {
        let mut model = model();
        let mut youtube_active = true;
        let response = handle_with_resolver(
            &mut model,
            "меня зовут Аня",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_ne!(response.intent.as_deref(), Some("open"));
        assert!(response.response.contains("Аня"));
    }

    #[test]
    fn stop_clears_youtube_context() {
        let mut model = model();
        let mut youtube_active = true;
        let response = handle_with_resolver(
            &mut model,
            "стоп",
            false,
            &mut youtube_active,
            &|_| panic!("resolver must not be called"),
        );
        assert_eq!(response.intent.as_deref(), Some("stop_youtube"));
        assert!(!youtube_active);
    }

    #[test]
    fn open_youtube_query_has_no_encoded_comma() {
        let action = open_action("Открой ютуб, трек фонари").unwrap();
        assert!(action.url.contains("search_query="));
        assert!(!action.url.contains("%2C"));
        assert!(action.url.contains("%D1%82%D1%80%D0%B5%D0%BA"));
    }
}
