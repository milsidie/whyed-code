use std::sync::OnceLock;

use serde::Deserialize;

use super::learning::normalize_text;

const EMOTIONS_CSV: &str = include_str!("data/emotions_lexicon.csv");
const PERSONALITY_JSON: &str = include_str!("data/personality.json");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EmotionDominant {
    Joy,
    Sadness,
    Anger,
    Fear,
    Tired,
    Misunderstanding,
    Neutral,
}

#[derive(Clone, Copy, PartialEq)]
enum LexEmotion {
    Joy,
    Sadness,
    Anger,
    Fear,
    Tired,
}

impl LexEmotion {
    fn parse(value: &str) -> Option<Self> {
        Some(match value.trim() {
            "joy" => LexEmotion::Joy,
            "sadness" => LexEmotion::Sadness,
            "anger" => LexEmotion::Anger,
            "fear" => LexEmotion::Fear,
            "tired" => LexEmotion::Tired,
            _ => return None,
        })
    }
    fn dominant(self) -> EmotionDominant {
        match self {
            LexEmotion::Joy => EmotionDominant::Joy,
            LexEmotion::Sadness => EmotionDominant::Sadness,
            LexEmotion::Anger => EmotionDominant::Anger,
            LexEmotion::Fear => EmotionDominant::Fear,
            LexEmotion::Tired => EmotionDominant::Tired,
        }
    }
    fn index(self) -> usize {
        match self {
            LexEmotion::Joy => 0,
            LexEmotion::Sadness => 1,
            LexEmotion::Anger => 2,
            LexEmotion::Fear => 3,
            LexEmotion::Tired => 4,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PersonalityProfile {
    #[serde(default)]
    pub sadness: Vec<String>,
    #[serde(default)]
    pub fear: Vec<String>,
    #[serde(default)]
    pub joy: Vec<String>,
    #[serde(default)]
    pub anger: Vec<String>,
    #[serde(default)]
    pub misunderstanding: Vec<String>,
    #[serde(default)]
    pub openers: Vec<String>,
    #[serde(default)]
    pub self_irony: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum MarkerMode {
    Chat,
    Sre,
}

pub struct PersonalityMarker {
    pub text: String,
    pub prefix: bool,
}

const BLOCKED_INTENTS: &[&str] = &[
    "sad",
    "happy",
    "tired",
    "anxiety_support",
    "anxiety",
    "meh",
    "fine",
    "feelings",
    "sleep",
    "repeat",
];

fn lexicon_static() -> &'static Vec<(String, LexEmotion, f32)> {
    static LEXICON: OnceLock<Vec<(String, LexEmotion, f32)>> = OnceLock::new();
    LEXICON.get_or_init(|| {
        EMOTIONS_CSV
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#') && !line.starts_with("stem;"))
            .filter_map(|line| {
                let mut parts = line.split(';');
                let stem = parts.next()?.trim().to_lowercase().replace('ё', "е");
                if stem.is_empty() {
                    return None;
                }
                let emotion = LexEmotion::parse(parts.next()?)?;
                let weight: f32 = parts.next()?.trim().parse().ok()?;
                Some((stem, emotion, weight.clamp(0.0, 1.0)))
            })
            .collect()
    })
}

fn profile_static() -> &'static PersonalityProfile {
    static PROFILE: OnceLock<PersonalityProfile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        serde_json::from_str(PERSONALITY_JSON).unwrap_or_default()
    })
}

pub struct PersonalityEngine {
    lexicon: Vec<(String, LexEmotion, f32)>,
    profile: PersonalityProfile,
    last_marker: String,
    cooldown: u8,
    turns_since_irony: usize,
    rng: u64,
}

impl Default for PersonalityEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PersonalityEngine {
    pub fn new() -> Self {
        Self {
            lexicon: lexicon_static().clone(),
            profile: profile_static().clone(),
            last_marker: String::new(),
            cooldown: 0,
            turns_since_irony: 0,
            rng: 0x2545f4914f6cdd1d,
        }
    }

    pub fn begin_turn(&mut self) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        self.turns_since_irony = self.turns_since_irony.saturating_add(1);
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    pub fn detect(&self, text: &str) -> EmotionDominant {
        let normalized = normalize_text(text);
        let tokens: Vec<&str> = normalized.split_whitespace().collect();
        let mut sums = [0.0f32; 5];
        for (index, token) in tokens.iter().enumerate() {
            let negated = index > 0 && matches!(tokens[index - 1], "не" | "нет" | "ни");
            let factor = if negated { 0.25 } else { 1.0 };
            let mut best: Option<(LexEmotion, f32)> = None;
            for (stem, emotion, weight) in &self.lexicon {
                if token.starts_with(stem.as_str())
                    && best.map(|(_, w)| *weight > w).unwrap_or(true)
                {
                    best = Some((*emotion, *weight));
                }
            }
            if let Some((emotion, weight)) = best {
                sums[emotion.index()] += weight * factor;
            }
        }
        let mut ranked: Vec<(usize, f32)> = sums.iter().copied().enumerate().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top = ranked[0].1;
        let second = ranked.get(1).map(|entry| entry.1).unwrap_or(0.0);
        if top >= 0.55 && top >= second + 0.15 {
            return match ranked[0].0 {
                0 => EmotionDominant::Joy,
                1 => EmotionDominant::Sadness,
                2 => EmotionDominant::Anger,
                3 => EmotionDominant::Fear,
                _ => EmotionDominant::Tired,
            };
        }
        if normalized.contains("не понимаю")
            || normalized.contains("непонятно")
            || normalized.contains("не понял")
            || normalized.contains("что значит")
        {
            return EmotionDominant::Misunderstanding;
        }
        EmotionDominant::Neutral
    }

    pub fn marker(
        &mut self,
        source: &str,
        mode: MarkerMode,
        intent_name: Option<&str>,
    ) -> Option<PersonalityMarker> {
        if let Some(intent) = intent_name {
            if BLOCKED_INTENTS.contains(&intent) {
                return None;
            }
        }
        if self.cooldown > 0 {
            return None;
        }
        let dominant = self.detect(source);
        let (pool, prefix): (&[String], bool) = match (mode, dominant) {
            (MarkerMode::Sre, EmotionDominant::Sadness) => (&self.profile.sadness, true),
            (MarkerMode::Sre, EmotionDominant::Fear) => (&self.profile.fear, true),
            (MarkerMode::Sre, _) => return None,
            (MarkerMode::Chat, EmotionDominant::Sadness) => (&self.profile.sadness, true),
            (MarkerMode::Chat, EmotionDominant::Fear) => (&self.profile.fear, true),
            (MarkerMode::Chat, EmotionDominant::Anger) => (&self.profile.anger, true),
            (MarkerMode::Chat, EmotionDominant::Joy) => (&self.profile.joy, false),
            (MarkerMode::Chat, EmotionDominant::Misunderstanding) => {
                (&self.profile.misunderstanding, true)
            }
            (MarkerMode::Chat, _) => return None,
        };
        let pool: Vec<String> = pool.to_vec();
        if pool.is_empty() {
            return None;
        }
        let mut index = (self.next_rand() as usize) % pool.len();
        if pool.len() > 1 && pool[index] == self.last_marker {
            index = (index + 1) % pool.len();
        }
        let text = pool[index].clone();
        self.last_marker = text.clone();
        self.cooldown = 3;
        Some(PersonalityMarker { text, prefix })
    }

    pub fn profile(&self) -> &PersonalityProfile {
        &self.profile
    }
}

impl From<LexEmotion> for EmotionDominant {
    fn from(value: LexEmotion) -> Self {
        value.dominant()
    }
}
