pub mod graph;
pub mod nlg;
pub mod trace;

pub use graph::{
    Edge, EdgeId, EdgeStatus, IngestReport, KnowledgeGraph, Node, NodeId, NodeKind, Provenance,
    RelationType, ResolveCtx, Resolved, TripletCandidate, MAX_EDGES, MAX_NODES,
};
pub use nlg::{
    apply_style, capitalize, GeneratedText, HallucinationRefusal, NlgState, PlanObject,
    ReasoningResult, SentencePlan, SpeechAct, SreQuery, StyleTag,
};
pub use trace::{ReasoningTrace, RuleId, TraceStep};

pub fn sre_enabled_from_env() -> bool {
    match std::env::var("WHYED_SRE") {
        Ok(v) => !matches!(
            v.trim().to_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        ),
        Err(_) => true,
    }
}

// Алиасы из ТЗ координатора.
pub type KgNode = Node;
pub type KgEdge = Edge;
pub use graph::NodeKind as NodeType;
