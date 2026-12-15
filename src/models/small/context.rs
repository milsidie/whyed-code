use std::collections::VecDeque;

pub const MAX_CONTEXT_TOKENS: usize = 256_000;

pub struct ConversationTurn {
    pub role: String,
    pub text: String,
    pub tokens: usize,
}

#[derive(Default)]
pub struct ConversationContext {
    turns: VecDeque<ConversationTurn>,
    used_tokens: usize,
    compacted: Vec<String>,
}

impl ConversationContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, role: &str, text: &str) {
        let tokens = estimate_tokens(text);
        self.turns.push_back(ConversationTurn {
            role: role.to_string(),
            text: text.to_string(),
            tokens,
        });
        self.used_tokens += tokens;
        self.compact();
    }

    fn compact(&mut self) {
        while self.used_tokens > MAX_CONTEXT_TOKENS {
            let Some(turn) = self.turns.pop_front() else {
                break;
            };
            self.used_tokens = self.used_tokens.saturating_sub(turn.tokens);
            self.compacted
                .push(format!("{}: {}", turn.role, truncate_text(&turn.text, 140)));
            if self.compacted.len() > 24 {
                self.compacted.remove(0);
            }
        }
    }

    pub fn token_count(&self) -> usize {
        self.used_tokens
    }

    pub fn turn_count(&self) -> usize {
        self.turns.len()
    }

    pub fn turns(&self) -> &VecDeque<ConversationTurn> {
        &self.turns
    }

    pub fn compacted_count(&self) -> usize {
        self.compacted.len()
    }

    pub fn report(&self) -> String {
        format!(
            "Окно контекста: {} сообщений, использовано около {} из {} токенов. Старые сообщения при переполнении сжимаются в {} кратких заметок, а текущая тема разговора сохраняется отдельно.",
            self.turns.len(),
            self.used_tokens,
            MAX_CONTEXT_TOKENS,
            self.compacted.len()
        )
    }
}

pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

fn truncate_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let truncated: String = text.chars().take(limit).collect();
    format!("{}…", truncated.trim_end())
}
