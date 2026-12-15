use crate::models::wikipedia;

use super::text::contains_any;

pub fn wiki_original_tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| {
                matches!(
                    c,
                    ',' | '.'
                        | '!'
                        | '?'
                        | ';'
                        | ':'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '«'
                        | '»'
                        | '"'
                        | '\''
                        | '`'
                )
            })
            .to_string()
        })
        .filter(|word| !word.is_empty())
        .collect()
}
pub fn wiki_norm_tokens(orig: &[String]) -> Vec<String> {
    orig.iter()
        .map(|word| word.to_lowercase().replace('ё', "е"))
        .collect()
}
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() {
        return b_chars.len();
    }
    if b_chars.is_empty() {
        return a_chars.len();
    }
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];
    for i in 1..=a_chars.len() {
        curr[0] = i;
        for j in 1..=b_chars.len() {
            let cost = if a_chars[i - 1] == b_chars[j - 1] {
                0
            } else {
                1
            };
            curr[j] = std::cmp::min(
                std::cmp::min(prev[j] + 1, curr[j - 1] + 1),
                prev[j - 1] + cost,
            );
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_chars.len()]
}
pub fn is_web_trigger_word(word: &str) -> bool {
    word == "инет"
        || word == "инета"
        || word == "инетом"
        || word == "инете"
        || word.starts_with("интернет")
        || word.starts_with("duckduckgo")
        || word.starts_with("дакдак")
        || word == "сети"
        || word == "сеть"
        || (word.starts_with("ин")
            && (edit_distance(word, "интернете") <= 2
                || edit_distance(word, "интернет") <= 2
                || edit_distance(word, "интернету") <= 2))
}
pub fn is_wiki_trigger_word(word: &str) -> bool {
    word == "вики" || word.starts_with("википед")
        || (word.starts_with("вики")
            && (edit_distance(word, "википедия") <= 2
                || edit_distance(word, "википедии") <= 2
                || edit_distance(word, "википедию") <= 2))
}
pub fn wiki_clean_query(orig: &[String], norm: &[String], mut start: usize) -> String {
    let mut end = orig.len();
    if start < end
        && matches!(
            norm[start].as_str(),
            "про" | "о" | "об" | "по" | "на" | "about" | "для" | "в" | "во"
        )
    {
        start += 1;
    }
    while end > start
        && matches!(
            norm[end - 1].as_str(),
            "пожалуйста"
                | "быстро"
                | "сейчас"
                | "давай"
                | "глянь"
                | "посмотри"
                | "найди"
                | "поищи"
                | "срочно"
        )
    {
        end -= 1;
    }
    if end <= start {
        String::new()
    } else {
        orig[start..end].join(" ")
    }
}
pub fn explicit_wiki_query(piece: &str) -> Option<String> {
    let orig = wiki_original_tokens(piece);
    if orig.is_empty() {
        return None;
    }
    let norm = wiki_norm_tokens(&orig);

    if let Some(index) = norm
        .iter()
        .position(|word| is_wiki_trigger_word(word))
    {
        let query = wiki_clean_query(&orig, &norm, index + 1);
        if !query.is_empty() {
            return Some(query);
        }
        let before: Vec<String> = (0..index)
            .filter(|&i| {
                !matches!(
                    norm[i].as_str(),
                    "найди"
                        | "поищи"
                        | "поискай"
                        | "посмотри"
                        | "проверь"
                        | "глянь"
                        | "расскажи"
                        | "покажи"
                        | "что"
                        | "где"
                        | "в"
                        | "во"
                        | "на"
                        | "по"
                        | "про"
                        | "о"
                        | "об"
                        | "давай"
                        | "пожалуйста"
                        | "мне"
                        | "быстро"
                        | "сейчас"
                        | "есть"
                        | "там"
                )
            })
            .map(|i| orig[i].clone())
            .collect();
        return Some(before.join(" "));
    }

    let verbs = [
        "найди",
        "поищи",
        "поискай",
        "посмотри",
        "проверь",
        "глянь",
        "search",
        "find",
    ];
    if let Some(verb_index) = norm.iter().position(|word| verbs.contains(&word.as_str())) {
        if let Some(relative) = norm[verb_index + 1..]
            .iter()
            .position(|word| matches!(word.as_str(), "про" | "о" | "об" | "about"))
        {
            return Some(wiki_clean_query(
                &orig,
                &norm,
                verb_index + 1 + relative + 1,
            ));
        }
        if let Some(relative) = norm[verb_index + 1..].iter().position(|word| {
            matches!(
                word.as_str(),
                "информацию"
                    | "информации"
                    | "статью"
                    | "статьи"
                    | "сведения"
                    | "сведений"
            )
        }) {
            return Some(wiki_clean_query(
                &orig,
                &norm,
                verb_index + 1 + relative + 1,
            ));
        }
    }

    None
}
pub fn explicit_web_query(piece: &str) -> Option<String> {
    let orig = wiki_original_tokens(piece);
    if orig.is_empty() {
        return None;
    }
    let norm = wiki_norm_tokens(&orig);
    let has_web = norm.iter().any(|word| is_web_trigger_word(word));
    let has_search = norm.iter().any(|word| {
        word.starts_with("загугл")
            || word.starts_with("поищ")
            || word.starts_with("найд")
            || word.starts_with("спрос")
            || word.starts_with("узнай")
            || word == "поиск"
            || matches!(
                word.as_str(),
                "посмотри" | "проверь" | "глянь" | "search" | "find"
            )
    });
    if !has_web && !norm.iter().any(|word| word.starts_with("загугл")) {
        return None;
    }
    if has_web
        && !has_search
        && !norm
            .iter()
            .any(|word| word.starts_with("расскаж") || word.starts_with("покажи"))
    {
        return None;
    }
    if let Some(query) = explicit_topic_query(piece) {
        if !query.trim().is_empty() && !wiki_query_is_marker_only(&query) {
            return Some(query);
        }
    }
    let filtered: Vec<String> = orig
        .iter()
        .zip(norm.iter())
        .filter(|(_, word)| !is_detail_stop_word(word) && !is_web_trigger_word(word))
        .map(|(word, _)| word.clone())
        .collect();
    if filtered.is_empty() {
        Some(String::new())
    } else {
        Some(filtered.join(" "))
    }
}
pub fn generic_wiki_query(piece: &str) -> Option<String> {
    let orig = wiki_original_tokens(piece);
    if orig.is_empty() {
        return None;
    }
    let norm = wiki_norm_tokens(&orig);

    let patterns: &[&[&str]] = &[
        &["что", "такое"],
        &["что", "это"],
        &["кто", "такой"],
        &["кто", "такая"],
        &["кто", "такие"],
        &["кто", "был"],
        &["кто", "была"],
        &["кто", "есть"],
        &["расскажи", "про"],
        &["расскажи", "о"],
        &["расскажи", "об"],
        &["что", "ты", "знаешь", "про"],
        &["что", "ты", "знаешь", "о"],
        &["что", "ты", "знаешь", "об"],
    ];
    for pattern in patterns {
        if norm.len() >= pattern.len()
            && pattern.iter().enumerate().all(|(i, word)| norm[i] == *word)
        {
            let query = wiki_clean_query(&orig, &norm, pattern.len());
            if !query.is_empty() {
                return Some(query);
            }
        }
    }

    if piece.contains('?') && orig.len() >= 3 {
        let mut start = 0;
        while start < norm.len()
            && start < 6
            && matches!(
                norm[start].as_str(),
                "и" | "а"
                    | "что"
                    | "кто"
                    | "когда"
                    | "где"
                    | "куда"
                    | "откуда"
                    | "почему"
                    | "зачем"
                    | "как"
                    | "какой"
                    | "какая"
                    | "какое"
                    | "какие"
                    | "такие"
                    | "такая"
                    | "такой"
                    | "такое"
                    | "в"
                    | "во"
                    | "на"
                    | "про"
                    | "о"
                    | "об"
                    | "у"
                    | "был"
                    | "была"
                    | "было"
                    | "были"
                    | "есть"
                    | "является"
            )
        {
            start += 1;
        }
        if start < norm.len() {
            let query = wiki_clean_query(&orig, &norm, start);
            if !query.is_empty() {
                let query_norm = wiki_norm_tokens(&wiki_original_tokens(&query));
                let has_second_person = query_norm.iter().any(|word| {
                    matches!(
                        word.as_str(),
                        "ты" | "тебя" | "тебе" | "твой" | "твоя" | "твое" | "вас" | "вам"
                    )
                });
                if !has_second_person {
                    return Some(query);
                }
            }
        }
    }

    let single_ok = orig.len() > 1
        || (orig[0]
            .chars()
            .next()
            .map(|c| c.is_uppercase())
            .unwrap_or(false)
            && !matches!(
                norm[0].as_str(),
                "ужас"
                    | "кошмар"
                    | "жесть"
                    | "блин"
                    | "капец"
                    | "фигня"
                    | "ерунда"
                    | "чушь"
                    | "скажи"
                    | "расскажи"
                    | "покажи"
                    | "назови"
                    | "ответь"
                    | "дай"
            ));
    if orig.len() <= 4
        && single_ok
        && norm.iter().any(|word| !is_detail_stop_word(word))
        && norm.iter().all(|word| {
            !matches!(
                word.as_str(),
                "я" | "мне"
                    | "меня"
                    | "ты"
                    | "тебе"
                    | "тебя"
                    | "мой"
                    | "моя"
                    | "мое"
                    | "наш"
                    | "наша"
                    | "наше"
                    | "у"
                    | "сегодня"
                    | "сейчас"
                    | "очень"
                    | "просто"
                    | "пожалуйста"
                    | "да"
                    | "нет"
                    | "ага"
                    | "угу"
                    | "хорошо"
                    | "ладно"
            )
        })
    {
        let query = wiki_clean_query(&orig, &norm, 0);
        if !query.is_empty() {
            return Some(query);
        }
    }

    None
}
#[derive(Clone, Copy)]
pub struct DetailFlags {
    pub level_hint: Option<wikipedia::DetailLevel>,
    pub aspect: wikipedia::WikiAspect,
    pub simple: bool,
    pub stepwise: bool,
    pub expansion: bool,
    pub explain: bool,
    pub style: wikipedia::WikiStyle,
}
impl Default for DetailFlags {
    fn default() -> Self {
        Self {
            level_hint: None,
            aspect: wikipedia::WikiAspect::General,
            simple: false,
            stepwise: false,
            expansion: false,
            explain: false,
            style: wikipedia::WikiStyle::Neutral,
        }
    }
}
#[derive(Clone)]
pub struct WikiTopicState {
    pub title: String,
    pub level: wikipedia::DetailLevel,
    pub expansions: usize,
    pub covered: Vec<String>,
}
pub fn is_detail_stop_word(word: &str) -> bool {
    if is_wiki_trigger_word(word) || is_web_trigger_word(word) {
        return true;
    }
    if matches!(
        word,
        "пожалуйста"
            | "теперь"
            | "проще"
            | "языком"
            | "языке"
            | "максимально"
            | "полностью"
            | "исчерпывающе"
            | "чуть"
            | "немного"
            | "кратко"
            | "коротко"
            | "очень"
            | "пошагово"
            | "стилем"
            | "стиля"
            | "потом"
            | "из"
            | "ест"
            | "едят"
            | "живет"
            | "живут"
            | "появился"
            | "появилась"
            | "появились"
            | "родился"
            | "родилась"
            | "мне"
            | "тебе"
            | "можешь"
            | "давай"
            | "это"
            | "этом"
            | "этой"
            | "этого"
            | "этим"
            | "его"
            | "её"
            | "ее"
            | "их"
            | "они"
            | "он"
            | "она"
            | "оно"
            | "ней"
            | "нём"
            | "нем"
            | "него"
            | "нее"
            | "том"
            | "той"
            | "тех"
            | "тот"
            | "та"
            | "те"
            | "такой"
            | "такая"
            | "такое"
            | "такие"
            | "что"
            | "кто"
            | "когда"
            | "где"
            | "куда"
            | "откуда"
            | "почему"
            | "зачем"
            | "как"
            | "какой"
            | "какая"
            | "какое"
            | "какие"
            | "чем"
            | "в"
            | "во"
            | "на"
            | "про"
            | "о"
            | "об"
            | "у"
            | "с"
            | "со"
            | "к"
            | "бы"
            | "есть"
            | "является"
            | "был"
            | "была"
            | "было"
            | "были"
            | "знаешь"
            | "знает"
            | "знаю"
            | "узнать"
            | "хочу"
            | "стоит"
            | "знать"
            | "больше"
            | "более"
            | "дальше"
            | "следующий"
            | "следующую"
            | "следующая"
            | "часть"
            | "раздел"
            | "главу"
            | "не"
            | "для"
            | "чего"
            | "нужен"
            | "нужна"
            | "нужно"
            | "нужны"
            | "чём"
            | "себя"
            | "меня"
            | "тебя"
            | "себе"
            | "простыми"
            | "словами"
            | "слово"
            | "просто"
            | "легко"
            | "понятно"
            | "новичку"
            | "новичка"
            | "шаг"
            | "шагом"
            | "шаги"
            | "за"
            | "разложи"
            | "по"
            | "порядку"
            | "принцип"
            | "работы"
            | "работает"
            | "устроен"
            | "устроена"
            | "устроено"
            | "устройство"
            | "факты"
            | "факт"
            | "а"
            | "и"
            | "найди"
            | "поищи"
            | "поискай"
            | "поиск"
            | "спроси"
            | "спросить"
            | "узнай"
            | "посмотри"
            | "проверь"
            | "глянь"
            | "раз"
            | "ещё"
            | "еще"
    ) {
        return true;
    }
    [
        "расскаж",
        "объясн",
        "продолж",
        "подробн",
        "поподробн",
        "полочк",
        "академич",
        "научн",
        "разговорн",
        "юмор",
        "сленг",
        "молодежн",
        "неформальн",
        "детск",
        "ребенк",
        "развернут",
        "расшир",
        "дополн",
        "останавлив",
        "попроще",
        "найд",
        "поищ",
        "пита",
        "истори",
        "происхожд",
        "появлен",
        "этимолог",
        "пород",
        "классификац",
        "разновидност",
        "подвид",
        "особенност",
        "состав",
        "состоит",
        "состо",
        "примен",
        "использ",
        "преимущ",
        "недостат",
        "достоинств",
        "придум",
        "изобрет",
        "создател",
        "существу",
        "бывают",
        "интересн",
        "любопытн",
        "удивительн",
        "свойств",
        "внешн",
        "признак",
        "механизм",
        "функционир",
        "протекает",
        "рацион",
        "корм",
        "загугл",
        "интернет",
    ]
    .iter()
    .any(|stem| word.starts_with(stem))
}
pub fn content_tokens(piece: &str) -> Vec<String> {
    let orig = wiki_original_tokens(piece);
    let norm = wiki_norm_tokens(&orig);
    orig.iter()
        .zip(norm.iter())
        .filter(|(_, word)| !is_detail_stop_word(word))
        .map(|(word, _)| word.clone())
        .collect()
}
pub fn detect_aspect(norm: &[String], joined: &str) -> wikipedia::WikiAspect {
    let starts = |stems: &[&str]| {
        norm.iter()
            .any(|word| stems.iter().any(|stem| word.starts_with(stem)))
    };

    if starts(&["пита", "рацион", "корм"])
        || contains_any(
            joined,
            &[
                "что едят",
                "что ест",
                "чем питаются",
                "чем питается",
                "что они едят",
            ],
        )
    {
        return wikipedia::WikiAspect::Food;
    }
    if starts(&["пород", "классификац", "разновидност", "подвид"])
        || contains_any(
            joined,
            &[
                "какие существуют виды",
                "какие бывают виды",
                "какие виды",
                "существующие виды",
            ],
        )
        || norm.iter().any(|word| word == "сорта" || word == "виды")
    {
        return wikipedia::WikiAspect::Types;
    }
    if starts(&["истори", "происхожд", "появлен", "этимолог", "одомашниван"])
        || contains_any(
            joined,
            &[
                "как появилось",
                "как появился",
                "как появились",
                "откуда произошло",
                "когда создали",
                "когда придумали",
                "когда изобрели",
                "когда появился",
                "когда появилась",
                "когда появились",
                "когда возник",
                "когда вышла",
                "когда вышел",
                "в каком году",
            ],
        )
    {
        return wikipedia::WikiAspect::History;
    }
    if starts(&[
        "придум",
        "изобрет",
        "создател",
        "создал",
        "основал",
        "основала",
        "разработал",
        "разработала",
    ]) || norm.iter().any(|word| word == "автор")
    {
        return wikipedia::WikiAspect::Creator;
    }
    if contains_any(joined, &["из чего состоит", "состоит из"])
        || starts(&["состав", "структур"])
        || norm.iter().any(|word| word == "состоит")
    {
        return wikipedia::WikiAspect::Composition;
    }
    if starts(&["преимущ", "недостат", "достоинств"])
        || contains_any(joined, &["плюсы и минусы", "плюсы", "минусы"])
    {
        return wikipedia::WikiAspect::ProsCons;
    }
    if contains_any(
        joined,
        &[
            "где используется",
            "где применяется",
            "для чего нужен",
            "для чего нужна",
            "для чего нужно",
            "зачем нужен",
            "зачем нужна",
        ],
    ) || starts(&["использу", "применен", "употребл"])
        || norm.iter().any(|word| word == "назначение")
    {
        return wikipedia::WikiAspect::Application;
    }
    if starts(&["интересн", "любопытн", "удивительн"])
        || contains_any(joined, &["стоит знать", "интересные факты"])
    {
        return wikipedia::WikiAspect::Interesting;
    }
    if contains_any(
        joined,
        &[
            "как работает",
            "как это работает",
            "как устроен",
            "как устроена",
            "как устроено",
            "принцип работы",
            "как происходит",
            "как протекает",
        ],
    ) || starts(&["механизм", "функционир", "протекает"])
        || norm
            .iter()
            .any(|word| word == "почему" || word == "работает")
    {
        return wikipedia::WikiAspect::Functioning;
    }
    if contains_any(joined, &["чем отличается", "внешний вид"])
        || starts(&[
            "особенност",
            "характер",
            "свойств",
            "внешн",
            "признак",
            "морфолог",
            "анатоми",
        ])
    {
        return wikipedia::WikiAspect::Characteristics;
    }

    wikipedia::WikiAspect::General
}
pub fn level_hint_from(joined: &str, norm: &[String]) -> Option<wikipedia::DetailLevel> {
    if contains_any(
        joined,
        &[
            "максимально подробно",
            "как можно подробнее",
            "очень подробно",
            "во всех подробностях",
            "расскажи все",
            "все что ты знаешь",
            "максимально полно",
            "исчерпывающе",
            "как можно больше",
            "все об этом",
            "все про это",
        ],
    ) {
        return Some(wikipedia::DetailLevel::Maximal);
    }
    if contains_any(
        joined,
        &[
            "подробнее",
            "поподробнее",
            "подробно",
            "детально",
            "развернуто",
            "чуть больше",
            "немного больше",
            "расскажи больше",
            "больше подробностей",
        ],
    ) || norm
        .iter()
        .any(|word| word.starts_with("расшир") || word.starts_with("дополн"))
    {
        return Some(wikipedia::DetailLevel::Detailed);
    }
    if norm
        .iter()
        .any(|word| word.starts_with("кратк") || word.starts_with("коротк") || word == "вкратце")
        || contains_any(joined, &["в двух словах", "одним предложением"])
    {
        return Some(wikipedia::DetailLevel::Brief);
    }
    None
}
pub fn flags_from_text(text: &str) -> DetailFlags {
    let orig = wiki_original_tokens(text);
    let norm = wiki_norm_tokens(&orig);
    let joined = norm.join(" ");
    let level_hint = level_hint_from(&joined, &norm);
    let expansion = level_hint.is_some()
        || norm.iter().any(|word| {
            word.starts_with("продолж")
                || word.starts_with("расшир")
                || word.starts_with("дополн")
                || matches!(word.as_str(), "дальше" | "еще")
        })
        || contains_any(
            &joined,
            &[
                "следующую часть",
                "следующий раздел",
                "не останавливайся",
                "узнать больше",
                "есть еще",
                "что еще",
            ],
        );
    let explain = norm.iter().any(|word| word.starts_with("объясн"))
        || contains_any(
            &joined,
            &[
                "простыми словами",
                "как работает",
                "как это работает",
                "как устроен",
                "как устроена",
                "принцип работы",
                "по полочкам",
                "для новичка",
                "разложи все",
            ],
        );
    let simple = contains_any(
        &joined,
        &[
            "простыми словами",
            "для новичка",
            "понятно новичку",
            "без сложных слов",
            "проще говоря",
            "легко понять",
        ],
    ) || norm
        .iter()
        .any(|word| word.starts_with("попроще") || word == "проще");
    let style = if contains_any(
        &joined,
        &[
            "для ребенка",
            "как ребенку",
            "как для ребенка",
            "малыш",
            "детям",
            "детей",
            "для детей",
            "детский",
            "пяти лет",
            "5 лет",
        ],
    ) || norm
        .iter()
        .any(|word| word.starts_with("ребенк") || word.starts_with("детск"))
    {
        wikipedia::WikiStyle::Child
    } else if contains_any(
        &joined,
        &[
            "академическим",
            "академический",
            "научным языком",
            "научный стиль",
            "по-научному",
            "серьезно",
            "строго",
            "официально",
        ],
    ) || norm
        .iter()
        .any(|word| word.starts_with("академич") || word.starts_with("научн"))
    {
        wikipedia::WikiStyle::Academic
    } else if contains_any(&joined, &["с юмором", "весело", "смешно", "юмор"])
        || norm
            .iter()
            .any(|word| word.starts_with("юмор") || word.starts_with("шути"))
    {
        wikipedia::WikiStyle::Humorous
    } else if contains_any(
        &joined,
        &[
            "сленгом",
            "сленг",
            "по-молодежному",
            "молодежно",
            "неформально",
            "по-пацански",
        ],
    ) || norm.iter().any(|word| {
        word.starts_with("сленг") || word.starts_with("молодежн") || word.starts_with("неформальн")
    }) {
        wikipedia::WikiStyle::Slang
    } else if contains_any(
        &joined,
        &["разговорный", "разговорным", "по-дружески", "разговорно"],
    ) || norm.iter().any(|word| word.starts_with("разговорн"))
    {
        wikipedia::WikiStyle::Conversational
    } else if simple {
        wikipedia::WikiStyle::Simple
    } else {
        wikipedia::WikiStyle::Neutral
    };
    let simple = simple || style == wikipedia::WikiStyle::Child;
    let stepwise = contains_any(
        &joined,
        &["пошагово", "по полочкам", "шаг за шагом", "по порядку"],
    ) || norm.iter().any(|word| word == "разложи");

    DetailFlags {
        level_hint,
        aspect: detect_aspect(&norm, &joined),
        simple,
        stepwise,
        expansion,
        explain,
        style,
    }
}
pub fn is_pronoun_topic(query: &str) -> bool {
    let orig = wiki_original_tokens(query);
    let norm = wiki_norm_tokens(&orig);
    match norm.first() {
        Some(first) => matches!(
            first.as_str(),
            "это"
                | "этом"
                | "этой"
                | "этого"
                | "этим"
                | "том"
                | "нём"
                | "нем"
                | "ней"
                | "него"
                | "нее"
                | "её"
                | "ее"
                | "их"
                | "них"
                | "себя"
                | "тебя"
                | "меня"
                | "он"
                | "она"
                | "они"
        ),
        None => true,
    }
}
pub fn wiki_query_is_marker_only(query: &str) -> bool {
    let orig = wiki_original_tokens(query);
    if orig.is_empty() {
        return true;
    }
    let norm = wiki_norm_tokens(&orig);
    norm.iter().all(|word| is_detail_stop_word(word))
}
pub fn explicit_topic_query(piece: &str) -> Option<String> {
    let orig = wiki_original_tokens(piece);
    if orig.is_empty() {
        return None;
    }
    let norm = wiki_norm_tokens(&orig);

    if let Some(query) = explicit_wiki_query(piece) {
        let query = query.trim().to_string();
        if !query.is_empty() && !wiki_query_is_marker_only(&query) {
            return Some(query);
        }
    }

    if let Some(index) = norm.windows(2).position(|pair| {
        pair[0] == "как"
            && matches!(
                pair[1].as_str(),
                "работает" | "устроен" | "устроена" | "устроено"
            )
    }) {
        let query = wiki_clean_query(&orig, &norm, index + 2);
        if !query.is_empty() && !is_pronoun_topic(&query) {
            return Some(query);
        }
    }

    for index in 0..norm.len() {
        if matches!(norm[index].as_str(), "про" | "о" | "об" | "about")
            && norm[..index].iter().all(|word| is_detail_stop_word(word))
        {
            let query = wiki_clean_query(&orig, &norm, index + 1);
            if query.is_empty() || is_pronoun_topic(&query) {
                return None;
            }
            return Some(query);
        }
    }

    let creation_stems = [
        "создал",
        "создали",
        "придум",
        "изобрет",
        "появил",
        "возник",
        "основан",
        "основал",
        "основала",
        "вышел",
        "вышла",
        "вышло",
    ];
    if norm.len() >= 3
        && norm[0] == "когда"
        && creation_stems
            .iter()
            .any(|stem| norm[1].starts_with(stem))
    {
        let query = wiki_clean_query(&orig, &norm, 2);
        if !query.is_empty() && !is_pronoun_topic(&query) {
            return Some(query);
        }
        return None;
    }
    if norm.len() >= 3
        && norm[0] == "кто"
        && creation_stems
            .iter()
            .any(|stem| norm[1].starts_with(stem))
    {
        let query = wiki_clean_query(&orig, &norm, 2);
        if !query.is_empty() && !is_pronoun_topic(&query) {
            return Some(query);
        }
        return None;
    }
    if norm.len() >= 4 && norm[0] == "в" && norm[1] == "каком" && norm[2] == "году" {
        let start = if creation_stems
            .iter()
            .any(|stem| norm[3].starts_with(stem))
        {
            4
        } else {
            3
        };
        if norm.len() > start {
            let query = wiki_clean_query(&orig, &norm, start);
            if !query.is_empty() && !is_pronoun_topic(&query) {
                return Some(query);
            }
        }
        return None;
    }

    let patterns: &[&[&str]] = &[
        &["что", "такое"],
        &["что", "это"],
        &["кто", "такой"],
        &["кто", "такая"],
        &["кто", "такие"],
        &["кто", "был"],
        &["кто", "была"],
        &["кто", "есть"],
        &["расскажи", "про"],
        &["расскажи", "о"],
        &["расскажи", "об"],
        &["что", "ты", "знаешь", "про"],
        &["что", "ты", "знаешь", "о"],
        &["что", "ты", "знаешь", "об"],
    ];
    for pattern in patterns {
        if norm.len() >= pattern.len()
            && pattern.iter().enumerate().all(|(i, word)| norm[i] == *word)
        {
            let query = wiki_clean_query(&orig, &norm, pattern.len());
            if !query.is_empty() && !is_pronoun_topic(&query) {
                return Some(query);
            }
        }
    }

    None
}
pub fn resolve_followup_level(
    flags: &DetailFlags,
    previous: Option<wikipedia::DetailLevel>,
) -> wikipedia::DetailLevel {
    if let Some(hint) = flags.level_hint {
        if hint == wikipedia::DetailLevel::Brief {
            return wikipedia::DetailLevel::Brief;
        }
        if hint == wikipedia::DetailLevel::Maximal {
            return wikipedia::DetailLevel::Maximal;
        }
        return match previous {
            Some(level) => std::cmp::max(level.next(), hint),
            None => hint,
        };
    }
    if flags.expansion {
        return previous
            .map(|level| level.next())
            .unwrap_or(wikipedia::DetailLevel::Detailed);
    }
    match previous {
        Some(level) if level >= wikipedia::DetailLevel::Normal => level,
        _ => wikipedia::DetailLevel::Normal,
    }
}
pub fn intent_wiki_query(name: &str) -> Option<&'static str> {
    match name {
        "rust" => Some("язык программирования Rust"),
        "python" => Some("Python"),
        "javascript" => Some("JavaScript"),
        "git" => Some("Git"),
        "linux" => Some("Linux"),
        "algorithms" => Some("Алгоритм"),
        "pets" => Some("Кошка"),
        _ => None,
    }
}
