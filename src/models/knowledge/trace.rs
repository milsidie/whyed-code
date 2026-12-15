use serde::{Deserialize, Serialize};

use super::graph::{EdgeId, KnowledgeGraph, NodeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleId {
    ExactLabel,
    Alias,
    Lemma,
    Stem5,
    ConsonantStem,
    Trigram,
    EditDistance,
    SynonymGroup,
    MemorySlot,
    IntentTopic,
    WikiDefinition,
    PredicateLexicon,
    WikiNumberValue,
    HeadingContext,
    SameAsCanonical,
    TransitivePath,
    ContradictionGuard,
    NegationGuard,
}

impl RuleId {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleId::ExactLabel => "ExactLabel",
            RuleId::Alias => "Alias",
            RuleId::Lemma => "Lemma",
            RuleId::Stem5 => "Stem5",
            RuleId::ConsonantStem => "ConsonantStem",
            RuleId::Trigram => "Trigram",
            RuleId::EditDistance => "EditDistance",
            RuleId::SynonymGroup => "SynonymGroup",
            RuleId::MemorySlot => "MemorySlot",
            RuleId::IntentTopic => "IntentTopic",
            RuleId::WikiDefinition => "WikiDefinition",
            RuleId::PredicateLexicon => "PredicateLexicon",
            RuleId::WikiNumberValue => "WikiNumberValue",
            RuleId::HeadingContext => "HeadingContext",
            RuleId::SameAsCanonical => "SameAsCanonical",
            RuleId::TransitivePath => "TransitivePath",
            RuleId::ContradictionGuard => "ContradictionGuard",
            RuleId::NegationGuard => "NegationGuard",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TraceStep {
    pub rule: RuleId,
    pub edge: Option<EdgeId>,
    pub node: Option<NodeId>,
    pub text_ru: String,
    pub confidence_before: f32,
    pub confidence_after: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReasoningTrace {
    pub trace_id: String,
    pub turn: usize,
    pub intent: Option<String>,
    pub steps: Vec<TraceStep>,
    pub path: Vec<NodeId>,
    pub used_nodes: Vec<NodeId>,
    pub final_confidence: f32,
}

pub fn render_trace(trace: &ReasoningTrace, kg: &KnowledgeGraph) -> String {
    let mut lines: Vec<String> = vec![format!(
        "Объяснение рассуждения (trace {}, ход {}):",
        trace.trace_id, trace.turn
    )];
    if let Some(intent) = &trace.intent {
        lines.push(format!("Тип запроса: {}", intent));
    }
    if !trace.path.is_empty() {
        let labels: Vec<String> = trace.path.iter().map(|&id| kg.scrub_label(id)).collect();
        lines.push(format!("Путь в графе: {}", labels.join(" → ")));
    }
    for (index, step) in trace.steps.iter().enumerate() {
        lines.push(format!(
            "{}. [{}] {} (уверенность {:.2} → {:.2})",
            index + 1,
            step.rule.as_str(),
            step.text_ru,
            step.confidence_before,
            step.confidence_after
        ));
    }
    lines.push(format!("Итоговая уверенность: {:.2}", trace.final_confidence));
    lines.join("\n")
}
