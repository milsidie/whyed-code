#[derive(Clone, Copy)]
pub struct Intent {
    pub name: &'static str,
    pub examples: &'static [&'static str],
    pub responses: &'static [&'static str],
}

pub mod chat;
pub mod fun;
pub mod interests;
pub mod life;
pub mod memory;
pub mod service;
pub mod social;
pub mod tech;
pub mod wiki;

pub fn intents() -> Vec<Intent> {
    let mut all = Vec::new();
    all.extend_from_slice(chat::CHAT_INTENTS);
    all.extend_from_slice(tech::TECH_INTENTS);
    all.extend_from_slice(fun::FUN_INTENTS);
    all.extend_from_slice(social::SOCIAL_INTENTS);
    all.extend_from_slice(life::LIFE_INTENTS);
    all.extend_from_slice(service::SERVICE_INTENTS);
    all.extend_from_slice(memory::MEMORY_INTENTS);
    all.extend_from_slice(interests::INTERESTS_INTENTS);
    all.extend_from_slice(wiki::WIKI_INTENTS);
    all.extend_from_slice(service::FALLBACK_INTENTS);
    all
}
