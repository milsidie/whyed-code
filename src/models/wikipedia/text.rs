use super::WikiSection;

pub fn parse_sections(text: &str) -> Vec<WikiSection> {
    let lines: Vec<&str> = text.lines().collect();
    let mut sections: Vec<WikiSection> = Vec::new();
    let mut heading = String::new();
    let mut paragraphs: Vec<String> = Vec::new();

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let prev_blank = i == 0 || lines[i - 1].trim().is_empty();
        let word_count = trimmed.split_whitespace().count();
        let is_heading = i > 0
            && prev_blank
            && trimmed.chars().count() <= 90
            && word_count <= 9
            && !trimmed.ends_with(['.', ',', '!', '?', ';', ':'])
            && !trimmed.starts_with(['*', '#', '-']);

        if is_heading {
            if paragraphs.is_empty() && !heading.is_empty() {
                heading = format!("{}: {}", heading, trimmed);
            } else {
                if !heading.is_empty() || !paragraphs.is_empty() {
                    sections.push(WikiSection {
                        heading: heading.clone(),
                        text: paragraphs.join(" "),
                    });
                }
                heading = trimmed.to_string();
                paragraphs.clear();
            }
        } else {
            paragraphs.push(trimmed.to_string());
        }
    }

    if !heading.is_empty() || !paragraphs.is_empty() {
        sections.push(WikiSection {
            heading,
            text: paragraphs.join(" "),
        });
    }

    sections
        .into_iter()
        .map(|section| WikiSection {
            heading: clean_wiki_text(&section.heading),
            text: clean_wiki_text(&section.text),
        })
        .filter(|section| !section.text.is_empty())
        .collect()
}
pub fn wiki_url(title: &str) -> String {
    let replaced = title.replace(' ', "_");
    let mut encoded = String::new();
    for byte in replaced.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'('
            | b')'
            | b',' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{:02X}", byte)),
        }
    }
    format!("https://ru.wikipedia.org/wiki/{}", encoded)
}
fn decode_entity(entity: &str) -> Option<String> {
    match entity {
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "amp" => Some("&".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        "nbsp" => Some(" ".to_string()),
        _ => {
            if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                let number = u32::from_str_radix(hex, 16).ok()?;
                char::from_u32(number).map(|c| c.to_string())
            } else if let Some(decimal) = entity.strip_prefix('#') {
                let number = decimal.parse::<u32>().ok()?;
                char::from_u32(number).map(|c| c.to_string())
            } else {
                None
            }
        }
    }
}
pub fn clean_wiki_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut in_tag = false;
    let mut in_bracket = false;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if ('\u{0300}'..='\u{036f}').contains(&c) {
            i += 1;
            continue;
        }

        if in_tag {
            if c == '>' {
                in_tag = false;
            }
            i += 1;
            continue;
        }

        if in_bracket {
            if c == ']' {
                in_bracket = false;
            }
            i += 1;
            continue;
        }

        if c == '<' {
            in_tag = true;
            out.push(' ');
            i += 1;
            continue;
        }

        if c == '[' {
            in_bracket = true;
            out.push(' ');
            i += 1;
            continue;
        }

        if c == '&' {
            let mut end = i + 1;
            while end < chars.len() && end <= i + 12 && chars[end] != ';' {
                end += 1;
            }
            if end < chars.len() && chars[end] == ';' && end > i + 1 {
                let entity: String = chars[i + 1..end].iter().collect();
                if let Some(decoded) = decode_entity(&entity) {
                    out.push_str(&decoded);
                    i = end + 1;
                    continue;
                }
            }
            out.push(c);
            i += 1;
            continue;
        }

        out.push(c);
        i += 1;
    }

    out.split_whitespace().collect::<Vec<&str>>().join(" ")
}
pub fn consonant_stem(text: &str) -> String {
    fingerprint(text)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_alphabetic() && !"аеиоуыэюя".contains(*c))
        .collect()
}
pub(super) fn fingerprint(text: &str) -> String {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<&str>>()
        .join(" ")
}
pub fn split_sentences(text: &str) -> Vec<String> {
    let clean = clean_wiki_text(text);
    let chars: Vec<char> = clean.chars().collect();
    let mut sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;

    for (i, &c) in chars.iter().enumerate() {
        current.push(c);
        if c == '(' {
            depth += 1;
        } else if c == ')' && depth > 0 {
            depth -= 1;
        }
        let abbreviation = if c == '.' {
            let mut start = i;
            while start > 0 && chars[start - 1].is_alphabetic() {
                start -= 1;
            }
            let word: String = chars[start..i].iter().collect::<String>().to_lowercase();
            let hyphenated = start >= 2 && chars[start - 1] == '-';
            let word_len = word.chars().count();
            word_len == 1
                || (hyphenated && word_len <= 5)
                || matches!(
                    word.as_str(),
                    "ок" | "др"
                        | "см"
                        | "рис"
                        | "им"
                        | "тыс"
                        | "млн"
                        | "млрд"
                        | "лат"
                        | "англ"
                )
        } else {
            false
        };
        let boundary = !abbreviation
            && depth == 0
            && matches!(c, '.' | '?' | '!')
            && (i + 1 == chars.len() || chars[i + 1].is_whitespace());
        if boundary {
            let sentence = current.trim().to_string();
            if !sentence.is_empty() {
                sentences.push(sentence);
            }
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        sentences.push(current.trim().to_string());
    }

    sentences
}
pub(crate) fn excluded_heading(heading: &str) -> bool {
    let normalized = fingerprint(heading);
    normalized.starts_with("список")
        || [
            "примечания",
            "ссылки",
            "литература",
            "источники",
            "см также",
            "комментарии",
            "библиография",
            "навигация",
        ]
        .iter()
        .any(|word| normalized.contains(word))
}
pub(super) fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
