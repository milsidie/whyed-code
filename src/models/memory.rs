use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub struct MemoryEvent {
    pub key: &'static str,
    pub value: String,
    pub previous: Option<String>,
    pub is_update: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct UserMemory {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub age: Option<u32>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub occupation: Option<String>,
    #[serde(default)]
    pub study: Option<String>,
    #[serde(default)]
    pub birthday: Option<String>,
    #[serde(default)]
    pub hobbies: Vec<String>,
    #[serde(default)]
    pub likes: Vec<String>,
    #[serde(default)]
    pub dislikes: Vec<String>,
    #[serde(default)]
    pub pets: Vec<String>,
    #[serde(default)]
    pub family: Vec<String>,
    #[serde(default)]
    pub plans: Vec<String>,
    #[serde(default)]
    pub facts: Vec<String>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

const CAPTURE_STOP: &[&str] = &[
    "и",
    "а",
    "но",
    "или",
    "мне",
    "меня",
    "я",
    "ты",
    "он",
    "она",
    "они",
    "мы",
    "вы",
    "у",
    "с",
    "со",
    "про",
    "потому",
    "что",
    "когда",
    "где",
    "очень",
    "просто",
    "сегодня",
    "завтра",
    "вечером",
    "утром",
    "днем",
    "днём",
    "ночью",
    "сейчас",
    "теперь",
    "потом",
    "всегда",
    "иногда",
    "пожалуйста",
    "уже",
    "еще",
    "ещё",
    "тоже",
    "также",
    "кстати",
    "например",
    "вообще",
    "совсем",
    "действительно",
    "конечно",
    "может",
    "наверное",
    "кажется",
    "потом",
    "затем",
];

const TRAILING_TRIM: &[&str] = &["в", "на", "с", "со", "по", "и", "а", "о", "об", "у", "к"];

const PROFESSIONS: &[&str] = &[
    "программист",
    "программистка",
    "разработчик",
    "разработчица",
    "дизайнер",
    "дизайнерка",
    "учитель",
    "учительница",
    "преподаватель",
    "врач",
    "медсестра",
    "медбрат",
    "инженер",
    "бухгалтер",
    "менеджер",
    "продавец",
    "повар",
    "водитель",
    "художник",
    "музыкант",
    "писатель",
    "журналист",
    "юрист",
    "спортсмен",
    "строитель",
    "электрик",
    "сантехник",
    "парикмахер",
    "фармацевт",
    "аналитик",
    "тестировщик",
    "маркетолог",
    "фотограф",
    "актер",
    "актриса",
    "переводчик",
    "ветеринар",
    "психолог",
    "экономист",
    "кассир",
    "официант",
    "бариста",
];

const PETS: &[&str] = &[
    "кот",
    "кошка",
    "кошку",
    "кота",
    "собака",
    "собаку",
    "пес",
    "пёс",
    "пса",
    "щенок",
    "щенка",
    "котенок",
    "котёнок",
    "котенка",
    "хомяк",
    "хомяка",
    "попугай",
    "попугая",
    "черепаха",
    "черепаху",
    "кролик",
    "кролика",
    "крыса",
    "крысу",
    "мышь",
    "мышку",
    "рыбка",
    "рыбку",
    "паук",
    "змея",
    "змею",
    "морская",
    "свинка",
];

const FAMILY: &[&str] = &[
    "брат",
    "брата",
    "братья",
    "сестра",
    "сестру",
    "сестры",
    "мама",
    "маму",
    "папа",
    "папу",
    "сын",
    "сына",
    "дочь",
    "дочери",
    "дочку",
    "муж",
    "мужа",
    "жена",
    "жену",
    "дедушка",
    "дедушку",
    "бабушка",
    "бабушку",
    "дядя",
    "дядю",
    "тетя",
    "тетю",
    "тётя",
    "тётю",
    "племянник",
    "племянника",
    "племянница",
    "племянницу",
    "родители",
    "родителей",
    "друг",
    "друга",
    "подруга",
    "подругу",
    "парень",
    "парня",
    "девушка",
    "девушку",
    "ребенок",
    "ребенка",
    "дети",
    "детей",
];

fn token_list(text: &str) -> Vec<String> {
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
                        | '—'
                        | '–'
                        | '-'
                )
            })
            .to_string()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn norm_word(word: &str) -> String {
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
                | '—'
                | '–'
        )
    })
    .to_lowercase()
    .replace('ё', "е")
}

fn norm_list(text: &str) -> (Vec<String>, Vec<String>) {
    let orig = token_list(text);
    let norm = orig.iter().map(|w| norm_word(w)).collect();
    (orig, norm)
}

fn normalized_phrase(text: &str) -> String {
    token_list(text)
        .iter()
        .map(|w| norm_word(w))
        .collect::<Vec<String>>()
        .join(" ")
}

fn tokens_joined(norm: &[String]) -> String {
    norm.join(" ")
}

fn is_stop(word: &str) -> bool {
    CAPTURE_STOP.contains(&word)
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn is_capitalized(word: &str) -> bool {
    word.chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false)
}

fn valid_name(norm_word: &str) -> bool {
    let count = norm_word.chars().count();
    (2..=20).contains(&count)
        && norm_word.chars().all(|c| c.is_alphabetic() || c == '-')
        && !matches!(
            norm_word,
            "как"
                | "что"
                | "где"
                | "когда"
                | "почему"
                | "сколько"
                | "кто"
                | "ты"
                | "я"
                | "он"
                | "она"
                | "они"
                | "это"
                | "очень"
                | "просто"
                | "тут"
                | "там"
                | "здесь"
                | "сегодня"
                | "завтра"
                | "сейчас"
                | "потом"
                | "работаю"
                | "живу"
                | "учусь"
                | "люблю"
                | "нравится"
                | "есть"
                | "был"
                | "была"
                | "было"
                | "были"
                | "устал"
                | "устала"
                | "рад"
                | "рада"
                | "счастлив"
                | "счастлива"
                | "готов"
                | "готова"
                | "дома"
                | "домашний"
                | "новый"
                | "старый"
                | "хороший"
                | "плохой"
                | "большой"
                | "маленький"
                | "первый"
                | "второй"
        )
}

fn find_seq(norm: &[String], seq: &[&str], from: usize) -> Option<usize> {
    if seq.is_empty() || norm.len() < seq.len() || from > norm.len().saturating_sub(seq.len()) {
        return None;
    }
    (from..=norm.len() - seq.len())
        .find(|&i| seq.iter().enumerate().all(|(j, word)| norm[i + j] == *word))
}

fn capture_tokens(orig: &[String], norm: &[String], start: usize, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = start;
    while i < norm.len() && out.len() < max {
        if i > start && is_stop(&norm[i]) {
            break;
        }
        if i == start && is_stop(&norm[i]) {
            return Vec::new();
        }
        if i > start
            && matches!(norm[i].as_str(), "в" | "на" | "с" | "со" | "по")
            && out.len() + 2 > max
        {
            break;
        }
        out.push(orig[i].clone());
        i += 1;
    }
    while out.len() > 1 {
        let last = norm_word(out.last().unwrap());
        if TRAILING_TRIM.contains(&last.as_str()) {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn capture_text(orig: &[String], norm: &[String], start: usize, max: usize) -> Option<String> {
    let parts = capture_tokens(orig, norm, start, max);
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

fn capture_list_values(
    orig: &[String],
    norm: &[String],
    start: usize,
    max: usize,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut index = start;
    loop {
        let parts = capture_tokens(orig, norm, index, max);
        if parts.is_empty() {
            break;
        }
        index += parts.len();
        out.push(parts.join(" "));
        if index < norm.len()
            && norm[index] == "и"
            && index + 1 < norm.len()
            && !is_stop(&norm[index + 1])
        {
            index += 1;
            continue;
        }
        break;
    }
    out
}

fn city_prepositional(city: &str) -> String {
    let mut words: Vec<String> = city.split_whitespace().map(String::from).collect();
    if let Some(last) = words.last_mut() {
        let mut chars: Vec<char> = last.chars().collect();
        if chars.len() > 2 {
            let last_index = chars.len() - 1;
            let tail = chars[last_index];
            if tail == 'у' || tail == 'а' {
                chars[last_index] = 'е';
            } else if tail == 'ь' || tail == 'я' {
                chars[last_index] = 'и';
            }
            *last = chars.into_iter().collect();
        }
    }
    words.join(" ")
}

fn capture_city(orig: &[String], norm: &[String], start: usize) -> Option<String> {
    if start >= norm.len() {
        return None;
    }
    let first = &norm[start];
    if first.chars().count() < 2
        || !first.chars().all(|c| c.is_alphabetic() || c == '-')
        || is_stop(first)
        || matches!(
            first.as_str(),
            "городе"
                | "стране"
                | "доме"
                | "дома"
                | "здесь"
                | "тут"
                | "там"
                | "маленьком"
                | "маленькая"
                | "маленький"
                | "большом"
                | "большая"
                | "большой"
                | "небольшом"
                | "своем"
                | "своём"
                | "родном"
                | "родная"
                | "родной"
                | "домашнем"
        )
    {
        return None;
    }
    let mut parts: Vec<String> = vec![capitalize(&orig[start])];
    let mut i = start + 1;
    while i < norm.len() && parts.len() < 3 {
        if is_stop(&norm[i]) || !is_capitalized(&orig[i]) {
            break;
        }
        if !norm[i].chars().all(|c| c.is_alphabetic() || c == '-') {
            break;
        }
        parts.push(orig[i].clone());
        i += 1;
    }
    Some(parts.join(" "))
}

fn apply_singleton(
    slot: &mut Option<String>,
    events: &mut Vec<MemoryEvent>,
    key: &'static str,
    value: String,
) {
    match slot.clone() {
        None => {
            *slot = Some(value.clone());
            events.push(MemoryEvent {
                key,
                value,
                previous: None,
                is_update: false,
            });
        }
        Some(old) => {
            if normalized_phrase(&old) == normalized_phrase(&value) {
                events.push(MemoryEvent {
                    key,
                    value,
                    previous: Some(old),
                    is_update: false,
                });
            } else {
                *slot = Some(value.clone());
                events.push(MemoryEvent {
                    key,
                    value,
                    previous: Some(old),
                    is_update: true,
                });
            }
        }
    }
}

fn apply_list(
    list: &mut Vec<String>,
    events: &mut Vec<MemoryEvent>,
    key: &'static str,
    value: String,
) {
    let norm_value = normalized_phrase(&value);
    let exists = list
        .iter()
        .any(|item| normalized_phrase(item) == norm_value);
    if exists {
        events.push(MemoryEvent {
            key,
            value,
            previous: None,
            is_update: false,
        });
    } else {
        list.push(value.clone());
        events.push(MemoryEvent {
            key,
            value,
            previous: None,
            is_update: false,
        });
    }
}

fn spoken_number_word(word: &str) -> Option<i64> {
    let value = match word {
        "ноль" => 0,
        "один" | "одна" => 1,
        "два" | "две" => 2,
        "три" => 3,
        "четыре" => 4,
        "пять" => 5,
        "шесть" => 6,
        "семь" => 7,
        "восемь" => 8,
        "девять" => 9,
        "десять" => 10,
        "одиннадцать" => 11,
        "двенадцать" => 12,
        "тринадцать" => 13,
        "четырнадцать" => 14,
        "пятнадцать" => 15,
        "шестнадцать" => 16,
        "семнадцать" => 17,
        "восемнадцать" => 18,
        "девятнадцать" => 19,
        "двадцать" => 20,
        "тридцать" => 30,
        "сорок" => 40,
        "пятьдесят" => 50,
        "шестьдесят" => 60,
        "семьдесят" => 70,
        "восемьдесят" => 80,
        "девяносто" => 90,
        "сто" => 100,
        "двести" => 200,
        "триста" => 300,
        "четыреста" => 400,
        "пятьсот" => 500,
        "шестьсот" => 600,
        "семьсот" => 700,
        "восемьсот" => 800,
        "девятьсот" => 900,
        _ => return None,
    };
    Some(value)
}

fn spoken_number_at(norm: &[String], start: usize) -> Option<(u32, usize)> {
    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut consumed = 0usize;
    while start + consumed < norm.len() {
        let Some(value) = spoken_number_word(&norm[start + consumed]) else {
            break;
        };
        current += value;
        consumed += 1;
    }
    if consumed == 0 {
        return None;
    }
    total += current;
    if (1..=120).contains(&total) {
        Some((total as u32, consumed))
    } else {
        None
    }
}

fn age_word(age: u32) -> &'static str {
    let last_two = age % 100;
    let last = age % 10;
    if (11..=14).contains(&last_two) {
        "лет"
    } else if last == 1 {
        "год"
    } else if (2..=4).contains(&last) {
        "года"
    } else {
        "лет"
    }
}

fn species_phrase(
    orig: &[String],
    norm: &[String],
    species_index: usize,
    lexicon: &[&str],
) -> Option<String> {
    if species_index >= norm.len() || !lexicon.contains(&norm[species_index].as_str()) {
        return None;
    }
    let display = match norm[species_index].as_str() {
        "кота" => "кот",
        "кошку" => "кошка",
        "собаку" => "собака",
        "пса" => "пес",
        "щенка" => "щенок",
        "котенка" => "котенок",
        "хомяка" => "хомяк",
        "попугая" => "попугай",
        "черепаху" => "черепаха",
        "кролика" => "кролик",
        "крысу" => "крыса",
        "мышку" => "мышь",
        "рыбку" => "рыбка",
        "змею" => "змея",
        "брата" => "брат",
        "сестру" => "сестра",
        "маму" => "мама",
        "папу" => "папа",
        "сына" => "сын",
        "дочку" => "дочь",
        "мужа" => "муж",
        "жену" => "жена",
        "дедушку" => "дедушка",
        "бабушку" => "бабушка",
        "дядю" => "дядя",
        "тетю" => "тетя",
        "племянника" => "племянник",
        "племянницу" => "племянница",
        "друга" => "друг",
        "подругу" => "подруга",
        "парня" => "парень",
        "девушку" => "девушка",
        "ребенка" => "ребенок",
        _ => "",
    };
    let mut phrase = if display.is_empty() {
        orig[species_index].clone()
    } else {
        display.to_string()
    };
    if species_index + 2 < norm.len() && norm[species_index + 1] == "зовут" {
        let name_index = species_index + 2;
        if valid_name(&norm[name_index]) {
            phrase = format!("{} {}", phrase, capitalize(&orig[name_index]));
            return Some(phrase);
        }
    }
    if species_index + 1 < norm.len() {
        let next = species_index + 1;
        if is_capitalized(&orig[next])
            && valid_name(&norm[next])
            && !lexicon.contains(&norm[next].as_str())
        {
            phrase = format!("{} {}", phrase, orig[next].clone());
        }
    }
    Some(phrase)
}

fn detect_owned(orig: &[String], norm: &[String], lexicon: &[&str], out: &mut Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    let mut push = |phrase: String, seen: &mut Vec<String>| {
        let key = normalized_phrase(&phrase);
        if !seen.contains(&key) {
            seen.push(key);
            out.push(phrase);
        }
    };
    let mut from = 0;
    while let Some(pos) = find_seq(norm, &["у", "меня", "есть"], from) {
        for offset in 0..=2 {
            let idx = pos + 3 + offset;
            if idx < norm.len() {
                if let Some(phrase) = species_phrase(orig, norm, idx, lexicon) {
                    push(phrase, &mut seen);
                    break;
                }
            }
        }
        from = pos + 1;
    }
    from = 0;
    while let Some(pos) = find_seq(norm, &["у", "меня", "живет"], from) {
        for offset in 0..=2 {
            let idx = pos + 3 + offset;
            if idx < norm.len() {
                if let Some(phrase) = species_phrase(orig, norm, idx, lexicon) {
                    push(phrase, &mut seen);
                    break;
                }
            }
        }
        from = pos + 1;
    }
    for i in 0..norm.len() {
        if !lexicon.contains(&norm[i].as_str()) {
            continue;
        }
        let possessive = i > 0
            && matches!(
                norm[i - 1].as_str(),
                "мой"
                    | "моя"
                    | "мое"
                    | "моего"
                    | "мою"
                    | "моей"
                    | "наш"
                    | "наша"
                    | "наше"
                    | "нашего"
                    | "нашу"
                    | "нашей"
            );
        let after_zovut = i + 1 < norm.len() && norm[i + 1] == "зовут";
        let at_start = i == 0 && i + 1 < norm.len() && is_capitalized(&orig[i + 1]);
        if possessive || after_zovut || at_start {
            if let Some(phrase) = species_phrase(orig, norm, i, lexicon) {
                push(phrase, &mut seen);
            }
        }
    }
}

fn matching_entries<'a>(list: &'a [String], arg_norm: &str) -> Vec<&'a String> {
    list.iter()
        .filter(|item| {
            let value = normalized_phrase(item);
            if value == arg_norm || value.contains(arg_norm) || arg_norm.contains(&value) {
                return true;
            }
            let item_tokens: Vec<&str> = value.split_whitespace().collect();
            arg_norm.split_whitespace().any(|arg_token| {
                arg_token.chars().count() >= 4
                    && item_tokens.iter().any(|item_token| {
                        let arg_stem: String = arg_token.chars().take(5).collect();
                        let item_stem: String = item_token.chars().take(5).collect();
                        arg_stem == item_stem && arg_stem.chars().count() >= 4
                    })
            })
        })
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0; b_chars.len() + 1];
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

impl UserMemory {
    pub fn load_default() -> Self {
        let path = default_path();
        let memory = Self {
            path: path.clone(),
            ..Self::default()
        };
        if let Some(path) = &path {
            if let Ok(text) = fs::read_to_string(path) {
                if let Ok(mut loaded) = serde_json::from_str::<UserMemory>(&text) {
                    loaded.path = Some((*path).clone());
                    return loaded;
                }
            }
        }
        memory
    }

    pub fn save(&self) {
        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(text) = serde_json::to_string_pretty(self) {
                let _ = fs::write(path, text);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.age.is_none()
            && self.location.is_none()
            && self.occupation.is_none()
            && self.study.is_none()
            && self.birthday.is_none()
            && self.hobbies.is_empty()
            && self.likes.is_empty()
            && self.dislikes.is_empty()
            && self.pets.is_empty()
            && self.family.is_empty()
            && self.plans.is_empty()
            && self.facts.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Self {
            path: self.path.clone(),
            ..Self::default()
        };
    }

    pub fn likes_text(&self) -> String {
        self.likes.join(", ")
    }

    pub fn dislikes_text(&self) -> String {
        self.dislikes.join(", ")
    }

    pub fn hobbies_text(&self) -> String {
        self.hobbies.join(", ")
    }

    pub fn pets_text(&self) -> String {
        self.pets.join(", ")
    }

    pub fn family_text(&self) -> String {
        self.family.join(", ")
    }

    pub fn plans_text(&self) -> String {
        self.plans.join(", ")
    }

    pub fn facts_text(&self) -> String {
        self.facts.join(", ")
    }

    pub fn about_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(name) = &self.name {
            parts.push(format!("тебя зовут {}", name));
        }
        if let Some(age) = self.age {
            parts.push(format!("возраст: {} {}", age, age_word(age)));
        }
        if let Some(location) = &self.location {
            if location.starts_with("в ") || location.starts_with("на ") {
                parts.push(format!("ты живёшь {}", location));
            } else {
                parts.push(format!("город: {}", location));
            }
        }
        if let Some(occupation) = &self.occupation {
            parts.push(format!("работа: {}", occupation));
        }
        if let Some(study) = &self.study {
            parts.push(format!("учёба: {}", study));
        }
        if !self.likes.is_empty() {
            parts.push(format!("нравится: {}", self.likes_text()));
        }
        if !self.dislikes.is_empty() {
            parts.push(format!("не нравится: {}", self.dislikes_text()));
        }
        if !self.hobbies.is_empty() {
            parts.push(format!("увлечения: {}", self.hobbies_text()));
        }
        if !self.pets.is_empty() {
            parts.push(format!("питомцы: {}", self.pets_text()));
        }
        if !self.family.is_empty() {
            parts.push(format!("семья: {}", self.family_text()));
        }
        if !self.plans.is_empty() {
            parts.push(format!("планы: {}", self.plans_text()));
        }
        if let Some(birthday) = &self.birthday {
            parts.push(format!("день рождения: {}", birthday));
        }
        if !self.facts.is_empty() {
            parts.push(format!("факты: {}", self.facts_text()));
        }
        if parts.is_empty() {
            return String::new();
        }
        format!("{}.", capitalize(&parts.join("; ")))
    }

    pub fn report(&self) -> String {
        if self.is_empty() {
            return "Я пока ничего о тебе не помню. Напиши, например: «меня зовут ...», «я живу в ...» или «мне нравится ...», и я всё запомню. Если захочешь что бы я забыла о тебе всё, для этого есть такая команда как /forget."
                .to_string();
        }
        let mut lines: Vec<String> = vec!["Что я о тебе помню:".to_string()];
        if let Some(name) = &self.name {
            lines.push(format!("• Имя: {}", name));
        }
        if let Some(age) = self.age {
            lines.push(format!("• Возраст: {} {}", age, age_word(age)));
        }
        if let Some(location) = &self.location {
            lines.push(format!("• Город или место жительства: {}", location));
        }
        if let Some(occupation) = &self.occupation {
            lines.push(format!("• Работа или профессия: {}", occupation));
        }
        if let Some(study) = &self.study {
            lines.push(format!("• Учёба: {}", study));
        }
        if let Some(birthday) = &self.birthday {
            lines.push(format!("• День рождения: {}", birthday));
        }
        if !self.hobbies.is_empty() {
            lines.push(format!("• Увлечения: {}", self.hobbies_text()));
        }
        if !self.likes.is_empty() {
            lines.push(format!("• Нравится: {}", self.likes_text()));
        }
        if !self.dislikes.is_empty() {
            lines.push(format!("• Не нравится: {}", self.dislikes_text()));
        }
        if !self.pets.is_empty() {
            lines.push(format!("• Питомцы: {}", self.pets_text()));
        }
        if !self.family.is_empty() {
            lines.push(format!("• Семья и близкие: {}", self.family_text()));
        }
        if !self.plans.is_empty() {
            lines.push(format!("• Планы: {}", self.plans_text()));
        }
        if !self.facts.is_empty() {
            lines.push(format!("• Факты о тебе: {}", self.facts_text()));
        }
        lines.join("\n")
    }

    pub fn learn_from(&mut self, text: &str) -> Vec<MemoryEvent> {
        let (orig, norm) = norm_list(text);
        let mut events: Vec<MemoryEvent> = Vec::new();
        if norm.is_empty() {
            return events;
        }

        let name_patterns: &[&[&str]] = &[
            &["меня", "зовут"],
            &["мое", "имя"],
            &["зови", "меня"],
            &["зовут", "меня"],
            &["call", "me"],
            &["my", "name", "is"],
        ];
        let mut found_name: Option<String> = None;
        for pattern in name_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                let idx = pos + pattern.len();
                if idx < norm.len() && valid_name(&norm[idx]) {
                    found_name = Some(capitalize(&orig[idx]));
                    break;
                }
            }
        }
        if found_name.is_none() {
            for i in 0..norm.len().saturating_sub(1) {
                if norm[i] == "меня"
                    && edit_distance(&norm[i + 1], "зовут") <= 2
                    && i + 2 < norm.len()
                    && valid_name(&norm[i + 2])
                {
                    found_name = Some(capitalize(&orig[i + 2]));
                    break;
                }
            }
        }
        if found_name.is_none()
            && norm.len() >= 2
            && norm[0] == "я"
            && is_capitalized(&orig[1])
            && valid_name(&norm[1])
        {
            found_name = Some(capitalize(&orig[1]));
        }
        if let Some(name) = found_name {
            apply_singleton(&mut self.name, &mut events, "name", name);
        }

        let mut found_age: Option<u32> = None;
        for i in 0..norm.len() {
            if norm[i] == "мой" && i + 2 < norm.len() && norm[i + 1] == "возраст" {
                if let Ok(age) = norm[i + 2].parse::<u32>() {
                    if (1..=120).contains(&age) {
                        found_age = Some(age);
                        break;
                    }
                } else if let Some((age, _consumed)) = spoken_number_at(&norm, i + 2) {
                    found_age = Some(age);
                    break;
                }
            }
            if norm[i] == "мне" {
                let mut idx = i + 1;
                if idx < norm.len() && norm[idx] == "уже" {
                    idx += 1;
                }
                if idx < norm.len() {
                    let candidate = norm[idx]
                        .parse::<u32>()
                        .ok()
                        .filter(|age| (1..=120).contains(age))
                        .map(|age| (age, 1usize))
                        .or_else(|| spoken_number_at(&norm, idx));
                    if let Some((age, consumed)) = candidate {
                        let end = idx + consumed;
                        let has_unit = end < norm.len()
                            && matches!(norm[end].as_str(), "лет" | "года" | "год" | "г");
                        let bare_end = end == norm.len();
                        if has_unit || bare_end {
                            found_age = Some(age);
                            break;
                        }
                    }
                }
            }
            if norm[i] == "i'm" || (norm[i] == "i" && i + 1 < norm.len() && norm[i + 1] == "am") {
                let idx = if norm[i] == "i'm" { i + 1 } else { i + 2 };
                if idx < norm.len() {
                    if let Ok(age) = norm[idx].parse::<u32>() {
                        if (1..=120).contains(&age) {
                            found_age = Some(age);
                            break;
                        }
                    }
                }
            }
        }
        if let Some(age) = found_age {
            let slot = &mut self.age;
            match *slot {
                None => {
                    *slot = Some(age);
                    events.push(MemoryEvent {
                        key: "age",
                        value: age.to_string(),
                        previous: None,
                        is_update: false,
                    });
                }
                Some(old) => {
                    if old == age {
                        events.push(MemoryEvent {
                            key: "age",
                            value: age.to_string(),
                            previous: Some(old.to_string()),
                            is_update: false,
                        });
                    } else {
                        *slot = Some(age);
                        events.push(MemoryEvent {
                            key: "age",
                            value: age.to_string(),
                            previous: Some(old.to_string()),
                            is_update: true,
                        });
                    }
                }
            }
        }

        let birthday_patterns: &[&[&str]] = &[
            &["мой", "день", "рождения"],
            &["дата", "рождения"],
            &["день", "рождения", "у", "меня"],
        ];
        for pattern in birthday_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                if let Some(value) = capture_text(&orig, &norm, pos + pattern.len(), 4) {
                    apply_singleton(&mut self.birthday, &mut events, "birthday", value);
                    break;
                }
            }
        }

        let mut location: Option<String> = None;
        let prep_patterns: &[&[&str]] = &[
            &["живу", "в"],
            &["живу", "на"],
            &["переехал", "в"],
            &["переехала", "в"],
            &["переехали", "в"],
            &["мой", "дом", "в"],
            &["мой", "дом", "на"],
        ];
        for pattern in prep_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                if let Some(city) = capture_city(&orig, &norm, pos + pattern.len()) {
                    let prep = pattern[pattern.len() - 1];
                    location = Some(format!("{} {}", prep, city_prepositional(&city)));
                    break;
                }
            }
        }
        if location.is_none() {
            if let Some(pos) = find_seq(&norm, &["мой", "город"], 0) {
                location = capture_city(&orig, &norm, pos + 2)
                    .map(|city| format!("в {}", city_prepositional(&city)));
            }
        }
        if location.is_none() {
            if let Some(pos) = find_seq(&norm, &["я", "из"], 0) {
                location = capture_city(&orig, &norm, pos + 2)
                    .map(|city| format!("в {}", city_prepositional(&city)));
            }
        }
        if location.is_none() {
            if let Some(pos) = find_seq(&norm, &["живу"], 0) {
                location = capture_city(&orig, &norm, pos + 1)
                    .map(|city| format!("в {}", city_prepositional(&city)));
            }
        }
        if let Some(value) = location {
            apply_singleton(&mut self.location, &mut events, "location", value);
        }

        let mut occupation: Option<String> = None;
        let occupation_patterns: &[&[&str]] = &[
            &["я", "работаю"],
            &["работаю"],
            &["моя", "профессия"],
            &["моя", "работа"],
        ];
        for pattern in occupation_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                let max = if pattern[pattern.len() - 1] == "работаю" {
                    3
                } else {
                    4
                };
                if let Some(value) = capture_text(&orig, &norm, pos + pattern.len(), max) {
                    let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                    if !matches!(first.as_str(), "мне" | "это" | "очень" | "тут" | "здесь")
                    {
                        occupation = Some(value);
                        break;
                    }
                }
            }
        }
        if occupation.is_none()
            && norm.len() >= 2
            && norm[0] == "я"
            && PROFESSIONS.contains(&norm[1].as_str())
        {
            occupation = Some(orig[1].clone());
        }
        if let Some(value) = occupation {
            apply_singleton(&mut self.occupation, &mut events, "occupation", value);
        }

        let mut study: Option<String> = None;
        let study_patterns: &[&[&str]] = &[&["я", "учусь"], &["учусь"], &["я", "изучаю"]];
        for pattern in study_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                let max = if pattern[pattern.len() - 1] == "изучаю" {
                    3
                } else {
                    4
                };
                if let Some(value) = capture_text(&orig, &norm, pos + pattern.len(), max) {
                    study = Some(value);
                    break;
                }
            }
        }
        if study.is_none()
            && norm.len() >= 2
            && norm[0] == "я"
            && matches!(
                norm[1].as_str(),
                "студент"
                    | "студентка"
                    | "школьник"
                    | "школьница"
                    | "ученик"
                    | "ученица"
            )
        {
            study = Some(capture_text(&orig, &norm, 1, 3).unwrap_or_else(|| orig[1].clone()));
        }
        if let Some(value) = study {
            apply_singleton(&mut self.study, &mut events, "study", value);
        }

        let mut pet_values: Vec<String> = Vec::new();
        detect_owned(&orig, &norm, PETS, &mut pet_values);
        let mut pet_events: Vec<MemoryEvent> = Vec::new();
        for value in pet_values {
            apply_list(&mut self.pets, &mut pet_events, "pets", value);
        }
        events.extend(pet_events);

        let mut family_values: Vec<String> = Vec::new();
        detect_owned(&orig, &norm, FAMILY, &mut family_values);
        let mut family_events: Vec<MemoryEvent> = Vec::new();
        for value in family_values {
            apply_list(&mut self.family, &mut family_events, "family", value);
        }
        events.extend(family_events);

        let joined = tokens_joined(&norm);

        let mut hobby_values: Vec<String> = Vec::new();
        for i in 0..norm.len() {
            if norm[i] == "увлекаюсь" {
                hobby_values.extend(capture_list_values(&orig, &norm, i + 1, 5));
            }
            if norm[i] == "хобби" {
                if let Some(value) = capture_text(&orig, &norm, i + 1, 5) {
                    let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                    if !matches!(first.as_str(), "это" | "мое" | "моё") {
                        hobby_values.push(value);
                    }
                }
            }
        }
        let mut hobby_events: Vec<MemoryEvent> = Vec::new();
        for value in hobby_values {
            apply_list(&mut self.hobbies, &mut hobby_events, "hobbies", value);
        }
        events.extend(hobby_events);

        let mut dislike_values: Vec<String> = Vec::new();
        let mut like_values: Vec<String> = Vec::new();
        for i in 0..norm.len() {
            let prev = if i > 0 { norm[i - 1].as_str() } else { "" };
            if norm[i] == "нравится" {
                if prev == "не" {
                    dislike_values.extend(capture_list_values(&orig, &norm, i + 1, 5));
                } else if norm[..=i].iter().any(|w| w == "мне") || i <= 2 {
                    for value in capture_list_values(&orig, &norm, i + 1, 5) {
                        let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                        if !matches!(first.as_str(), "когда" | "как" | "что" | "тебя" | "тебе")
                        {
                            like_values.push(value);
                        }
                    }
                }
            }
            if norm[i] == "люблю" {
                let has_ya = norm[..=i].iter().any(|w| w == "я") || i <= 1;
                if has_ya {
                    for value in capture_list_values(&orig, &norm, i + 1, 5) {
                        let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                        if first == "тебя" || first == "тебе" || first == "вас" {
                            continue;
                        }
                        if prev == "не" {
                            dislike_values.push(value);
                        } else {
                            like_values.push(value);
                        }
                    }
                }
            }
            if norm[i] == "обожаю" && (norm[..=i].iter().any(|w| w == "я") || i <= 1) {
                for value in capture_list_values(&orig, &norm, i + 1, 5) {
                    let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                    if first != "тебя" && first != "тебе" && first != "вас" {
                        like_values.push(value);
                    }
                }
            }
            if norm[i] == "ненавижу" {
                dislike_values.extend(capture_list_values(&orig, &norm, i + 1, 5));
            }
        }
        let _ = joined;
        let mut conflict_norms: Vec<String> = Vec::new();
        let mut conflict_display: Vec<String> = Vec::new();
        for value in like_values.iter().chain(dislike_values.iter()) {
            let norm = normalized_phrase(value);
            let in_likes = like_values
                .iter()
                .any(|item| normalized_phrase(item) == norm);
            let in_dislikes = dislike_values
                .iter()
                .any(|item| normalized_phrase(item) == norm);
            let saved_conflict = self
                .likes
                .iter()
                .chain(self.dislikes.iter())
                .any(|item| normalized_phrase(item) == norm)
                && (self
                    .likes
                    .iter()
                    .any(|item| normalized_phrase(item) == norm)
                    && self
                        .dislikes
                        .iter()
                        .any(|item| normalized_phrase(item) == norm)
                    || (in_likes
                        && self
                            .dislikes
                            .iter()
                            .any(|item| normalized_phrase(item) == norm))
                    || (in_dislikes
                        && self
                            .likes
                            .iter()
                            .any(|item| normalized_phrase(item) == norm)));
            if ((in_likes && in_dislikes) || saved_conflict)
                && !conflict_norms.contains(&norm)
            {
                conflict_norms.push(norm);
                conflict_display.push(value.clone());
            }
        }
        if !conflict_norms.is_empty() {
            self.likes
                .retain(|item| !conflict_norms.contains(&normalized_phrase(item)));
            self.dislikes
                .retain(|item| !conflict_norms.contains(&normalized_phrase(item)));
        }
        let is_conflict_value = |value: &str, first_tokens: &[&str]| -> bool {
            let norm = normalized_phrase(value);
            conflict_norms.iter().any(|conflict| {
                if norm == *conflict {
                    return true;
                }
                let mut parts = norm.splitn(2, ' ');
                let first = parts.next().unwrap_or("");
                let rest = parts.next().unwrap_or("");
                first_tokens.contains(&first) && rest == conflict.as_str()
            })
        };
        like_values.retain(|value| !is_conflict_value(value, &["ненавижу"]));
        dislike_values.retain(|value| !is_conflict_value(value, &["люблю"]));

        let mut like_events: Vec<MemoryEvent> = Vec::new();
        for value in like_values {
            apply_list(&mut self.likes, &mut like_events, "likes", value);
        }
        events.extend(like_events);
        let mut dislike_events: Vec<MemoryEvent> = Vec::new();
        for value in dislike_values {
            apply_list(&mut self.dislikes, &mut dislike_events, "dislikes", value);
        }
        events.extend(dislike_events);
        let mut ambivalent_events: Vec<MemoryEvent> = Vec::new();
        for display in &conflict_display {
            apply_list(
                &mut self.facts,
                &mut ambivalent_events,
                "facts",
                format!("любит и не любит {}", display),
            );
        }
        events.extend(ambivalent_events);

        let mut plan_values: Vec<String> = Vec::new();
        for i in 0..norm.len() {
            if matches!(norm[i].as_str(), "планирую" | "собираюсь") {
                plan_values.extend(capture_list_values(&orig, &norm, i + 1, 6));
            }
            if norm[i] == "план" || norm[i] == "планы" {
                if let Some(value) = capture_text(&orig, &norm, i + 1, 6) {
                    let first = norm_word(value.split_whitespace().next().unwrap_or(""));
                    if first != "какие" && first != "какой" {
                        plan_values.push(value);
                    }
                }
            }
            if norm[i] == "хочу" && (norm[..=i].iter().any(|w| w == "я") || i <= 1) {
                let parts = capture_tokens(&orig, &norm, i + 1, 6);
                if parts.len() >= 2 {
                    let first = norm_word(&parts[0]);
                    let verb_like = first.ends_with("ть")
                        || first.ends_with("ти")
                        || first.ends_with("чь")
                        || parts.len() >= 3;
                    if verb_like
                        && !matches!(
                            first.as_str(),
                            "тебя"
                                | "тебе"
                                | "вас"
                                | "когда"
                                | "как"
                                | "знать"
                                | "узнать"
                                | "спросить"
                                | "рассказать"
                                | "понять"
                                | "услышать"
                                | "посмотреть"
                                | "увидеть"
                        )
                    {
                        plan_values.push(parts.join(" "));
                    }
                }
            }
        }
        let mut plan_events: Vec<MemoryEvent> = Vec::new();
        for value in plan_values {
            apply_list(&mut self.plans, &mut plan_events, "plans", value);
        }
        events.extend(plan_events);

        let fact_patterns: &[&[&str]] = &[
            &["запомни", "что"],
            &["запомните", "что"],
            &["помни", "что"],
            &["помните", "что"],
            &["запомни"],
            &["запомните"],
            &["факт", "обо", "мне"],
        ];
        for pattern in fact_patterns {
            if let Some(pos) = find_seq(&norm, pattern, 0) {
                let start = pos + pattern.len();
                let mut end = (start + 14).min(orig.len());
                while end > start + 1 && CAPTURE_STOP.contains(&norm[end - 1].as_str()) {
                    end -= 1;
                }
                if end > start {
                    let value = orig[start..end].join(" ");
                    let cleaned = capitalize(&value);
                    let fact_norm = normalized_phrase(&cleaned);
                    let duplicate = events.iter().any(|event| {
                        let event_norm = normalized_phrase(&event.value);
                        !event_norm.is_empty()
                            && event_norm
                                .split_whitespace()
                                .all(|token| fact_norm.split_whitespace().any(|part| part == token))
                    });
                    if !duplicate {
                        let mut fact_events: Vec<MemoryEvent> = Vec::new();
                        apply_list(&mut self.facts, &mut fact_events, "facts", cleaned);
                        events.extend(fact_events);
                    }
                    break;
                }
            }
        }

        events
    }

    pub fn forget_matching(&mut self, arg: &str) -> Vec<String> {
        let arg_norm = normalized_phrase(arg);
        if arg_norm.is_empty() {
            return Vec::new();
        }
        let mut removed: Vec<String> = Vec::new();

        let arg_tokens: Vec<String> = arg_norm.split_whitespace().map(String::from).collect();
        let all_words = arg_tokens
            .iter()
            .any(|w| w == "все" || w == "всю" || w == "всё");
        let all_phrase = matches!(
            arg_norm.as_str(),
            "все"
                | "всё"
                | "все полностью"
                | "всю информацию"
                | "обо мне"
                | "все обо мне"
                | "про все"
                | "про всё"
                | "про всю"
                | "всё про"
                | "все про"
        ) || (all_words && arg_tokens.len() <= 3 && arg_norm.contains("обо"));
        if all_phrase {
            if let Some(name) = &self.name {
                removed.push(format!("имя: {}", name));
            }
            if let Some(age) = self.age {
                removed.push(format!("возраст: {}", age));
            }
            if let Some(location) = &self.location {
                removed.push(format!("город: {}", location));
            }
            if let Some(occupation) = &self.occupation {
                removed.push(format!("работу: {}", occupation));
            }
            if let Some(study) = &self.study {
                removed.push(format!("учёбу: {}", study));
            }
            removed.extend(self.hobbies.iter().cloned());
            removed.extend(self.likes.iter().cloned());
            removed.extend(self.dislikes.iter().cloned());
            removed.extend(self.pets.iter().cloned());
            removed.extend(self.family.iter().cloned());
            removed.extend(self.plans.iter().cloned());
            removed.extend(self.facts.iter().cloned());
            self.clear();
            return removed;
        }

        let dislike_generic = arg_norm.contains("не люблю")
            || arg_norm.contains("не нравится")
            || arg_norm.contains("нелюбим");
        if dislike_generic && !self.dislikes.is_empty() {
            removed.extend(self.dislikes.iter().cloned());
            self.dislikes.clear();
        }

        if (arg_norm.contains("имя") || arg_norm.contains("зовут")) && self.name.is_some() {
            removed.push(format!("имя: {}", self.name.clone().unwrap()));
            self.name = None;
        }
        let age_match = self.age.is_some()
            && (arg_norm.contains("возраст")
                || arg_tokens
                    .iter()
                    .filter_map(|w| w.parse::<u32>().ok())
                    .any(|n| Some(n) == self.age));
        if age_match {
            removed.push(format!("возраст: {}", self.age.unwrap()));
            self.age = None;
        }
        if (arg_norm.contains("город")
            || arg_norm.contains("страну")
            || arg_norm.contains("страна")
            || arg_norm.contains("где я живу")
            || arg_norm.contains("живу"))
            && self.location.is_some()
        {
            removed.push(format!("город: {}", self.location.clone().unwrap()));
            self.location = None;
        }
        if (arg_norm.contains("професси") || arg_norm.contains("работ"))
            && self.occupation.is_some()
        {
            removed.push(format!("работу: {}", self.occupation.clone().unwrap()));
            self.occupation = None;
        }
        if (arg_norm.contains("учеб")
            || arg_norm.contains("учёб")
            || arg_norm.contains("университет")
            || arg_norm.contains("институт"))
            && self.study.is_some()
        {
            removed.push(format!("учёбу: {}", self.study.clone().unwrap()));
            self.study = None;
        }
        if (arg_norm.contains("день рождения") || arg_norm.contains("рождения"))
            && self.birthday.is_some()
        {
            removed.push(format!("день рождения: {}", self.birthday.clone().unwrap()));
            self.birthday = None;
        }
        if (arg_norm.contains("питомц") || arg_norm.contains("животн")) && !self.pets.is_empty()
        {
            removed.extend(self.pets.iter().cloned());
            self.pets.clear();
        }
        if (arg_norm.contains("семь") || arg_norm.contains("семью") || arg_norm.contains("близких"))
            && !self.family.is_empty()
        {
            removed.extend(self.family.iter().cloned());
            self.family.clear();
        }
        if arg_norm.contains("план") && !self.plans.is_empty() {
            removed.extend(self.plans.iter().cloned());
            self.plans.clear();
        }
        if (arg_norm.contains("хобби") || arg_norm.contains("увлечен")) && !self.hobbies.is_empty()
        {
            removed.extend(self.hobbies.iter().cloned());
            self.hobbies.clear();
        }
        if !dislike_generic
            && (arg_norm.contains("люблю")
                || arg_norm.contains("нравится")
                || arg_norm.contains("любим"))
            && !self.likes.is_empty()
        {
            removed.extend(self.likes.iter().cloned());
            self.likes.clear();
        }

        if arg_norm.chars().count() >= 2 {
            if let Some(name) = &self.name {
                if normalized_phrase(name) == arg_norm
                    || normalized_phrase(name).contains(&arg_norm)
                {
                    removed.push(format!("имя: {}", name.clone()));
                    self.name = None;
                }
            }
            if let Some(location) = &self.location {
                let value = normalized_phrase(location);
                if value == arg_norm || value.contains(&arg_norm) || arg_norm.contains(&value) {
                    removed.push(format!("город: {}", location.clone()));
                    self.location = None;
                }
            }
            if let Some(occupation) = &self.occupation {
                let value = normalized_phrase(occupation);
                if value == arg_norm || value.contains(&arg_norm) || arg_norm.contains(&value) {
                    removed.push(format!("работу: {}", occupation.clone()));
                    self.occupation = None;
                }
            }
            if let Some(study) = &self.study {
                let value = normalized_phrase(study);
                if value == arg_norm || value.contains(&arg_norm) || arg_norm.contains(&value) {
                    removed.push(format!("учёбу: {}", study.clone()));
                    self.study = None;
                }
            }
            if let Some(birthday) = &self.birthday {
                let value = normalized_phrase(birthday);
                if value == arg_norm || value.contains(&arg_norm) || arg_norm.contains(&value) {
                    removed.push(format!("день рождения: {}", birthday.clone()));
                    self.birthday = None;
                }
            }
            for (list, label) in [
                (&mut self.hobbies, ""),
                (&mut self.likes, ""),
                (&mut self.dislikes, ""),
                (&mut self.pets, ""),
                (&mut self.family, ""),
                (&mut self.plans, ""),
                (&mut self.facts, ""),
            ] {
                let hits = matching_entries(list, &arg_norm);
                if hits.is_empty() {
                    continue;
                }
                let hit_values: Vec<String> = hits.iter().map(|s| (*s).clone()).collect();
                let _ = label;
                for value in &hit_values {
                    if !removed.contains(value) {
                        removed.push(value.clone());
                    }
                }
                list.retain(|item| !hit_values.contains(item));
            }
        }

        removed
    }
}

fn default_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".whyed_memory.json"))
}
