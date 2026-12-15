use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

const RUST_KB_JSON: &str = include_str!("rust_kb.json");

#[derive(Clone, Debug, Deserialize)]
pub struct KeywordInfo {
    pub description: String,
    #[serde(default)]
    pub example: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TypeInfo {
    pub description: String,
    #[serde(default)]
    pub methods: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CodePattern {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RustKnowledgeBase {
    #[serde(default)]
    pub keywords: HashMap<String, KeywordInfo>,
    #[serde(default)]
    pub types: HashMap<String, TypeInfo>,
    #[serde(default)]
    pub patterns: Vec<CodePattern>,
}

pub fn load_rust_kb() -> &'static RustKnowledgeBase {
    static KB: OnceLock<RustKnowledgeBase> = OnceLock::new();
    KB.get_or_init(|| serde_json::from_str(RUST_KB_JSON).unwrap_or_default())
}

pub fn keyword_info(name: &str) -> Option<&'static KeywordInfo> {
    load_rust_kb().keywords.get(name)
}

pub fn type_info(name: &str) -> Option<&'static TypeInfo> {
    load_rust_kb().types.get(name)
}

pub fn pattern_by_id(id: &str) -> Option<&'static CodePattern> {
    load_rust_kb().patterns.iter().find(|pattern| pattern.id == id)
}
