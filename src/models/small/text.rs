use std::collections::HashMap;

pub(super) fn normalize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect()
}
pub(super) fn joined_words(text: &str) -> String {
    normalize(text).join(" ")
}
pub(super) fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}
pub(crate) fn features(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let words = normalize(text);

    for (index, word) in words.iter().enumerate() {
        let chars: Vec<char> = word.chars().collect();
        let stem: String = chars.iter().take(5).collect();
        out.push(format!("w:{}", stem));
        out.push(format!("u:{}", word));

        if index + 1 < words.len() {
            out.push(format!("b:{}_{}", word, words[index + 1]));
        }

        let padded: Vec<char> = std::iter::once('^')
            .chain(chars.iter().copied())
            .chain(std::iter::once('$'))
            .collect();

        for gram in padded.windows(3) {
            out.push(format!("t:{}", gram.iter().collect::<String>()));
        }
    }

    out
}
pub(super) fn vectorize(
    list: Vec<String>,
    idf: &HashMap<String, f32>,
    default_idf: f32,
) -> HashMap<String, f32> {
    let mut counts: HashMap<String, f32> = HashMap::new();

    for feature in list {
        *counts.entry(feature).or_insert(0.0) += 1.0;
    }

    for (feature, value) in counts.iter_mut() {
        *value *= idf.get(feature).copied().unwrap_or(default_idf);
    }

    let mut keys: Vec<&String> = counts.keys().collect();
    keys.sort();
    let norm = keys
        .iter()
        .map(|key| {
            let value = counts[*key];
            value * value
        })
        .sum::<f32>()
        .sqrt();

    if norm > 0.0 {
        for value in counts.values_mut() {
            *value /= norm;
        }
    }

    counts
}
pub(super) fn cosine(a: &HashMap<String, f32>, b: &HashMap<String, f32>) -> f32 {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut keys: Vec<&String> = small
        .keys()
        .filter(|key| large.contains_key(*key))
        .collect();
    keys.sort();
    keys.iter().map(|key| small[*key] * large[*key]).sum()
}
fn is_decimal(chars: &[char], i: usize) -> bool {
    i > 0 && i + 1 < chars.len() && chars[i - 1].is_ascii_digit() && chars[i + 1].is_ascii_digit()
}
pub(super) fn split_sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();

    for (i, &c) in chars.iter().enumerate() {
        let abbreviation = if c == '.' {
            let mut start = i;
            while start > 0 && chars[start - 1].is_alphabetic() {
                start -= 1;
            }
            let word: String = chars[start..i]
                .iter()
                .collect::<String>()
                .to_lowercase()
                .replace('ё', "е");
            let hyphenated = start >= 2 && chars[start - 1] == '-';
            word.chars().count() == 1
                || (hyphenated && word.chars().count() <= 5)
                || matches!(
                    word.as_str(),
                    "ок"
                        | "тыс"
                        | "млн"
                        | "млрд"
                        | "др"
                        | "см"
                        | "рис"
                        | "им"
                        | "лат"
                        | "англ"
                        | "стр"
                        | "г"
                        | "т"
                        | "е"
                )
        } else {
            false
        };
        let boundary = matches!(c, '.' | '?' | '!' | ';' | '\n' | '…')
            && !(c == '.' && is_decimal(&chars, i))
            && !abbreviation;

        if boundary {
            if !current.trim().is_empty() {
                out.push(current.trim().to_string());
            }
            current.clear();
        } else {
            current.push(c);
        }
    }

    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }

    out
}
pub(super) fn split_clauses(sentence: &str) -> Vec<String> {
    let chars: Vec<char> = sentence.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();

    for (i, &c) in chars.iter().enumerate() {
        let previous_word = current
            .split_whitespace()
            .last()
            .map(|word| {
                word.trim_matches(|ch: char| !ch.is_alphanumeric())
                    .to_lowercase()
                    .replace('ё', "е")
            })
            .unwrap_or_default();
        let first_word = current
            .split_whitespace()
            .next()
            .map(|word| {
                word.trim_matches(|ch: char| !ch.is_alphanumeric())
                    .to_lowercase()
                    .replace('ё', "е")
            })
            .unwrap_or_default();
        let keep_clause = matches!(
            previous_word.as_str(),
            "запомни" | "запомните" | "помни" | "помните"
        ) || matches!(
            first_word.as_str(),
            "запомни"
                | "запомните"
                | "помни"
                | "помните"
                | "забудь"
                | "удали"
                | "забыть"
        );

        if c == ',' && !is_decimal(&chars, i) && !keep_clause {
            if !current.trim().is_empty() {
                out.push(current.trim().to_string());
            }
            current.clear();
        } else {
            current.push(c);
        }
    }

    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }

    out
}
pub(super) fn split_and(text: &str) -> Vec<String> {
    text.split(" и ")
        .flat_map(|part| part.split(" И "))
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}
pub(super) fn drop_trailing_question(text: &str) -> String {
    let trimmed = text.trim_end();

    if !trimmed.ends_with('?') {
        return trimmed.to_string();
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let last = chars.len() - 1;

    match chars[..last]
        .iter()
        .rposition(|c| matches!(*c, '.' | '!' | '?'))
    {
        Some(position) => chars[..=position].iter().collect(),
        None => {
            let body = &trimmed[..trimmed.len() - '?'.len_utf8()];
            let lowered = body.to_lowercase();
            for marker in [", а как", ", а у тебя", ", а ты"] {
                if let Some(position) = lowered.rfind(marker) {
                    if lowered[position..].contains("как")
                        || lowered[position..].contains("у тебя")
                    {
                        let cut = body[..position].trim_end().to_string();
                        if cut.is_empty() {
                            return trimmed.to_string();
                        }
                        return format!("{}.", cut.trim_end_matches('.'));
                    }
                }
            }
            trimmed.to_string()
        }
    }
}
pub(super) fn is_time_and_date(text: &str) -> bool {
    let joined = joined_words(text);
    let has_time = contains_any(
        &joined,
        &[
            "который час",
            "сколько времени",
            "сколько сейчас времени",
            "какое сейчас время",
            "который сейчас час",
            "сколько на часах",
        ],
    );
    let has_date = contains_any(
        &joined,
        &[
            "какой сегодня день",
            "какое сегодня число",
            "какой день недели",
            "какая сегодня дата",
            "какая дата сегодня",
            "какое число сегодня",
            "какой сегодня",
        ],
    );
    has_time && has_date
}
pub(super) fn first_matching<'a>(items: &'a [String], needles: &[&str]) -> Option<&'a str> {
    items
        .iter()
        .find(|item| {
            let lowered = item.to_lowercase().replace('ё', "е");
            needles.iter().any(|needle| lowered.contains(needle))
        })
        .map(|item| item.as_str())
}
