use std::collections::HashMap;

use super::graph::{EdgeId, EdgeStatus, KnowledgeGraph, NodeId, NodeKind, Provenance, RelationType};
use super::trace::{RuleId, TraceStep};
use crate::models::learning::normalize_text;
use crate::models::small::wiki_query::DetailFlags;
use crate::models::wikipedia::{apply_style_words, WikiStyle};

pub type StyleTag = WikiStyle;

pub fn style_from_flags(f: &DetailFlags, prev: Option<StyleTag>, is_followup: bool) -> StyleTag {
    if f.style != WikiStyle::Neutral {
        f.style
    } else if f.simple {
        WikiStyle::Simple
    } else if is_followup {
        prev.unwrap_or(WikiStyle::Neutral)
    } else {
        WikiStyle::Neutral
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpeechAct {
    Assert,
    Explain,
    AnswerWhy,
    AnswerHow,
    Clarify,
    Contrast,
}

impl SpeechAct {
    pub fn as_str(self) -> &'static str {
        match self {
            SpeechAct::Assert => "утверждение",
            SpeechAct::Explain => "объяснение",
            SpeechAct::AnswerWhy => "почему",
            SpeechAct::AnswerHow => "как",
            SpeechAct::Clarify => "уточнение",
            SpeechAct::Contrast => "контраст",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlanObject {
    Node(NodeId),
    Literal(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    And,
    Contrast,
    Because,
}

pub struct Clause {
    pub predicate: RelationType,
    pub object: PlanObject,
    pub edge: Option<EdgeId>,
    pub negated: bool,
    pub link: Link,
}

pub struct SentencePlan {
    pub subject: NodeId,
    pub predicate: RelationType,
    pub object: PlanObject,
    pub clauses: Vec<Clause>,
    pub intent: SpeechAct,
    pub style: StyleTag,
    pub confidence: f32,
    pub used_nodes: Vec<NodeId>,
    pub used_edges: Vec<EdgeId>,
    pub is_followup: bool,
    pub trace: Vec<TraceStep>,
}

pub struct ReasoningResult {
    pub path: Vec<NodeId>,
    pub edges: Vec<EdgeId>,
    pub confidence: f32,
    pub trace: Vec<TraceStep>,
}

impl ReasoningResult {
    pub fn explanation_trace(&self) -> Vec<String> {
        self.trace.iter().map(|s| s.text_ru.clone()).collect()
    }
}

pub struct GeneratedText {
    pub content: String,
    pub style: StyleTag,
    pub sources: Vec<u64>,
    pub confidence: f32,
    pub trace_steps: Vec<TraceStep>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HallucinationRefusal {
    LowConfidence { conf: f32 },
    NoPath { from: NodeId, to: NodeId },
    NoCausalSupport,
    StaleEdges,
    WeakEdgeOnly,
    ScrubbedObject,
    AmbiguousPolarity,
    RepeatLast,
    TopicMismatch,
    PrivacyOwner,
    UnsupportedAct,
}

pub struct VerbForm {
    pub form: &'static str,
    pub you: &'static str,
    pub i: &'static str,
    pub intensity: f32,
    pub styles: &'static [StyleTag],
}

const NEUTRAL: &[StyleTag] = &[];
const SLANG: &[StyleTag] = &[WikiStyle::Slang];
const ACADEMIC_ONLY: &[StyleTag] = &[WikiStyle::Academic];
const CHILD_ONLY: &[StyleTag] = &[WikiStyle::Child];

fn thesaurus(relation: RelationType) -> &'static [VerbForm] {
    match relation {
        RelationType::Likes => &[
            VerbForm { form: "любит", you: "любишь", i: "люблю", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "обожает", you: "обожаешь", i: "обожаю", intensity: 0.95, styles: NEUTRAL },
            VerbForm { form: "ценит", you: "ценишь", i: "ценю", intensity: 0.6, styles: NEUTRAL },
            VerbForm { form: "балдеет", you: "балдеешь", i: "балдею", intensity: 0.9, styles: SLANG },
        ],
        RelationType::Dislikes => &[
            VerbForm { form: "не любит", you: "не любишь", i: "не люблю", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "терпеть не может", you: "терпеть не можешь", i: "терпеть не могу", intensity: 0.95, styles: NEUTRAL },
        ],
        RelationType::LocatedIn => &[
            VerbForm { form: "находится", you: "находишься", i: "нахожусь", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "расположен", you: "расположен", i: "расположен", intensity: 0.65, styles: NEUTRAL },
        ],
        RelationType::IsA => &[
            VerbForm { form: "является", you: "являешься", i: "являюсь", intensity: 0.6, styles: ACADEMIC_ONLY },
        ],
        RelationType::Causes => &[
            VerbForm { form: "вызывает", you: "вызываешь", i: "вызываю", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "приводит к", you: "приводишь к", i: "привожу к", intensity: 0.65, styles: NEUTRAL },
        ],
        RelationType::CausedBy => &[
            VerbForm { form: "возникает из-за", you: "возникаешь из-за", i: "возникаю из-за", intensity: 0.65, styles: NEUTRAL },
        ],
        RelationType::Startles => &[
            VerbForm { form: "пугает", you: "пугаешь", i: "пугаю", intensity: 0.7, styles: NEUTRAL },
        ],
        RelationType::FearedBy => &[
            VerbForm { form: "боится", you: "боишься", i: "боюсь", intensity: 0.7, styles: NEUTRAL },
        ],
        RelationType::Eats => &[
            VerbForm { form: "ест", you: "ешь", i: "ем", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "питается", you: "питаешься", i: "питаюсь", intensity: 0.65, styles: NEUTRAL },
            VerbForm { form: "кушает", you: "кушаешь", i: "кушаю", intensity: 0.6, styles: CHILD_ONLY },
        ],
        RelationType::HasPart => &[
            VerbForm { form: "включает", you: "включаешь", i: "включаю", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "состоит из", you: "состоишь из", i: "состою из", intensity: 0.65, styles: NEUTRAL },
        ],
        RelationType::PartOf => &[
            VerbForm { form: "входит в состав", you: "входишь в состав", i: "вхожу в состав", intensity: 0.7, styles: NEUTRAL },
        ],
        RelationType::GreaterThan => &[
            VerbForm { form: "больше, чем", you: "больше, чем", i: "больше, чем", intensity: 0.8, styles: NEUTRAL },
        ],
        RelationType::LessThan => &[
            VerbForm { form: "меньше, чем", you: "меньше, чем", i: "меньше, чем", intensity: 0.8, styles: NEUTRAL },
        ],
        RelationType::UsedFor => &[
            VerbForm { form: "используется для", you: "используешься для", i: "используюсь для", intensity: 0.7, styles: NEUTRAL },
            VerbForm { form: "юзается для", you: "юзаешься для", i: "юзаюсь для", intensity: 0.7, styles: SLANG },
        ],
        RelationType::InterestedIn => &[
            VerbForm { form: "интересуется", you: "интересуешься", i: "интересуюсь", intensity: 0.7, styles: NEUTRAL },
        ],
        _ => &[],
    }
}

pub struct NlgState {
    rng: u64,
    last_verb: Option<String>,
    last_style: StyleTag,
}

impl NlgState {
    pub fn from_seed(seed: u64) -> Self {
        Self {
            rng: seed | 1,
            last_verb: None,
            last_style: WikiStyle::Neutral,
        }
    }
    pub fn last_style(&self) -> StyleTag {
        self.last_style
    }
    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }
    fn pick<'a>(&mut self, candidates: &'a [VerbForm], style: StyleTag) -> Option<&'a VerbForm> {
        if candidates.is_empty() {
            return None;
        }
        let pool: Vec<&'a VerbForm> = candidates
            .iter()
            .filter(|v| v.styles.is_empty() || v.styles.contains(&style))
            .collect();
        let pool: Vec<&'a VerbForm> = if pool.is_empty() {
            candidates.iter().collect()
        } else {
            pool
        };
        let no_rep: Vec<&'a VerbForm> = pool
            .iter()
            .filter(|v| self.last_verb.as_deref() != Some(v.form))
            .copied()
            .collect();
        let pick_pool: &[&'a VerbForm] = if no_rep.len() < pool.len() && !no_rep.is_empty() {
            &no_rep
        } else {
            &pool
        };
        let index = (self.next_rand() as usize) % pick_pool.len();
        let chosen: &'a VerbForm = pick_pool[index];
        self.last_verb = Some(chosen.form.to_string());
        Some(chosen)
    }
}

pub struct SreQuery {
    pub act: SpeechAct,
    pub subject: NodeId,
    pub object: Option<NodeId>,
    pub relation_hint: Option<RelationType>,
    pub style: StyleTag,
    pub recent_assistant: Vec<String>,
    pub last_topic: Option<NodeId>,
    pub is_followup: bool,
    pub resolve_steps: Vec<TraceStep>,
}

fn is_user_node(graph: &KnowledgeGraph, id: NodeId) -> bool {
    graph.get(id).map(|n| n.kind == NodeKind::User).unwrap_or(false)
}

fn is_whyed_node(graph: &KnowledgeGraph, id: NodeId) -> bool {
    graph
        .get(id)
        .map(|n| n.label.eq_ignore_ascii_case("whyed"))
        .unwrap_or(false)
}

fn subject_label(graph: &KnowledgeGraph, id: NodeId) -> String {
    if is_user_node(graph, id) {
        return "ты".into();
    }
    if is_whyed_node(graph, id) {
        return "я".into();
    }
    graph.display_label(id)
}

fn label_nom(graph: &KnowledgeGraph, id: NodeId) -> String {
    if is_user_node(graph, id) {
        return "ты".into();
    }
    if is_whyed_node(graph, id) {
        return "я".into();
    }
    graph.display_label(id)
}

fn label_acc(graph: &KnowledgeGraph, id: NodeId) -> String {
    if is_user_node(graph, id) {
        return "тебя".into();
    }
    if is_whyed_node(graph, id) {
        return "меня".into();
    }
    if let Some(node) = graph.get(id) {
        if let Some(v) = node.attrs.get("form_acc").and_then(|x| x.as_str()) {
            return v.to_string();
        }
        let label = &node.label;
        let lower = label.to_lowercase().replace('ё', "е");
        let chars: Vec<char> = lower.chars().collect();
        if matches!(node.kind, NodeKind::Concept | NodeKind::Entity) && chars.len() > 3 {
            if let Some(last) = chars.last() {
                if *last == 'а' {
                    let mut out: String = chars[..chars.len() - 1].iter().collect();
                    out.push('у');
                    return capitalize_like(label, &out);
                }
                if *last == 'я' {
                    let mut out: String = chars[..chars.len() - 1].iter().collect();
                    out.push('ю');
                    return capitalize_like(label, &out);
                }
            }
        }
        label.clone()
    } else {
        "<missing>".into()
    }
}

fn label_gen(graph: &KnowledgeGraph, id: NodeId) -> String {
    if is_user_node(graph, id) {
        return "тебя".into();
    }
    if is_whyed_node(graph, id) {
        return "меня".into();
    }
    if let Some(node) = graph.get(id) {
        if let Some(v) = node.attrs.get("form_gen").and_then(|x| x.as_str()) {
            return v.to_string();
        }
        let label = &node.label;
        let lower = label.to_lowercase().replace('ё', "е");
        let chars: Vec<char> = lower.chars().collect();
        if chars.len() > 3 {
            if let Some(last) = chars.last() {
                if *last == 'а' {
                    let mut out: String = chars[..chars.len() - 1].iter().collect();
                    let prev = chars[chars.len() - 2];
                    out.push(if matches!(prev, 'ш' | 'ж' | 'ч' | 'щ') { 'и' } else { 'ы' });
                    return capitalize_like(label, &out);
                }
                if *last == 'я' {
                    let mut out: String = chars[..chars.len() - 1].iter().collect();
                    out.push('и');
                    return capitalize_like(label, &out);
                }
                if !"аеиоуыэюя".contains(*last) {
                    if lower.ends_with("ец") {
                        let mut out: String = chars[..chars.len() - 2].iter().collect();
                        out.push_str("ца");
                        return capitalize_like(label, &out);
                    }
                    if *last == 'й' {
                        let mut out: String = chars[..chars.len() - 1].iter().collect();
                        out.push('я');
                        return capitalize_like(label, &out);
                    }
                    return format!("{}{}", label, "а");
                }
            }
        }
        label.clone()
    } else {
        "<missing>".into()
    }
}

fn capitalize_like(original: &str, lower_form: &str) -> String {
    let proper = original
        .chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false);
    if proper {
        capitalize(lower_form)
    } else {
        lower_form.to_string()
    }
}

pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn verb_for(
    state: &mut NlgState,
    graph: &KnowledgeGraph,
    subject: NodeId,
    relation: RelationType,
    style: StyleTag,
) -> String {
    let candidates = thesaurus(relation);
    let Some(chosen) = state.pick(candidates, style) else {
        return String::new();
    };
    if is_user_node(graph, subject) {
        chosen.you.to_string()
    } else if is_whyed_node(graph, subject) {
        chosen.i.to_string()
    } else {
        chosen.form.to_string()
    }
}

fn render_relation(
    state: &mut NlgState,
    graph: &KnowledgeGraph,
    subject: NodeId,
    relation: RelationType,
    object: NodeId,
    style: StyleTag,
) -> String {
    let s = subject_label(graph, subject);
    match relation {
        RelationType::Likes | RelationType::Dislikes => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_acc(graph, object))
        }
        RelationType::IsA => {
            if style == WikiStyle::Academic {
                format!("{} является {}", s, label_nom(graph, object))
            } else {
                format!("{} — это {}", s, label_nom(graph, object))
            }
        }
        RelationType::LocatedIn => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} в {}", s, verb, label_nom(graph, object))
        }
        RelationType::Eats => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_acc(graph, object))
        }
        RelationType::HasPart => {
            let targets: Vec<NodeId> = graph
                .neighbors(subject)
                .into_iter()
                .filter(|(_, rel, _)| *rel == RelationType::HasPart)
                .map(|(_, _, t)| t)
                .collect();
            if targets.len() > 1 {
                let labels: Vec<String> = targets.iter().map(|&t| label_nom(graph, t)).collect();
                let (head, tail) = labels.split_at(labels.len() - 1);
                format!("{} состоит из {} и {}", s, head.join(", "), tail[0])
            } else {
                let verb = verb_for(state, graph, subject, relation, style);
                format!("{} {} {}", s, verb, label_acc(graph, object))
            }
        }
        RelationType::PartOf => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_gen(graph, object))
        }
        RelationType::CreatedBy => {
            let creator = label_nom(graph, object);
            let thing = if is_whyed_node(graph, subject) {
                "меня".to_string()
            } else {
                label_acc(graph, subject)
            };
            format!("{} создал {}", creator, thing)
        }
        RelationType::Causes => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("Из-за {} {} {}", label_gen(graph, subject), verb, label_nom(graph, object))
        }
        RelationType::CausedBy => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_gen(graph, object))
        }
        RelationType::Startles => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_acc(graph, object))
        }
        RelationType::FearedBy => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_gen(graph, object))
        }
        RelationType::UsedFor => {
            let verb = verb_for(state, graph, subject, relation, style);
            format!("{} {} {}", s, verb, label_gen(graph, object))
        }
        RelationType::GreaterThan => format!("{} больше, чем {}", s, label_nom(graph, object)),
        RelationType::LessThan => format!("{} меньше, чем {}", s, label_nom(graph, object)),
        RelationType::Equal => format!("{} — это {}", s, label_nom(graph, object)),
        RelationType::Owns | RelationType::HasPet => {
            if is_user_node(graph, subject) {
                format!("У тебя есть {}", label_nom(graph, object))
            } else {
                format!("{} владеет {}", s, label_nom(graph, object))
            }
        }
        RelationType::InterestedIn => {
            if is_user_node(graph, subject) {
                format!("Тебя интересует {}", label_nom(graph, object))
            } else {
                let verb = verb_for(state, graph, subject, relation, style);
                format!("{} {} {}", s, verb, label_nom(graph, object))
            }
        }
        RelationType::RelatedTo => format!("{} связан с {}", s, label_nom(graph, object)),
        RelationType::Before => format!("{} происходит раньше, чем {}", s, label_nom(graph, object)),
        RelationType::After => format!("{} происходит позже, чем {}", s, label_nom(graph, object)),
        RelationType::HasProperty => {
            let obj = label_nom(graph, object);
            format!("{}: {}", s, obj)
        }
        RelationType::MentionedWith => format!("{} упоминается вместе с {}", s, label_nom(graph, object)),
        RelationType::SameAs => format!("{} — это то же самое, что {}", s, label_nom(graph, object)),
    }
}

fn digit_runs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn neg_count(text: &str) -> usize {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            let lower = w.to_lowercase().replace('ё', "е");
            lower == "не"
        })
        .count()
}

pub fn apply_style(text: &str, style: StyleTag) -> String {
    let before_digits = digit_runs(text);
    let before_neg = neg_count(text);
    let mut out = apply_style_words(text, style);
    match style {
        WikiStyle::Academic => {
            out = out.replace("происходит", "осуществляется");
        }
        WikiStyle::Conversational => {
            if !out.starts_with("Кстати") {
                out = format!("Кстати, {}", lower_first(&out));
            }
        }
        WikiStyle::Child if out.split_whitespace().count() > 20 => {
            out = match out.find(", потому что") {
                Some(pos) => {
                    let (head, tail) = out.split_at(pos);
                    format!("{}. Это потому, что{}", head, &tail[", потому что".len()..])
                }
                None => out,
            };
        }
        WikiStyle::Child => {}
        _ => {}
    }
    if digit_runs(&out) == before_digits && neg_count(&out) == before_neg {
        out
    } else {
        text.to_string()
    }
}

fn weakest_provenance<'a>(graph: &'a KnowledgeGraph, edges: &[EdgeId]) -> Option<&'a Provenance> {
    let rank = |p: &Provenance| match p {
        Provenance::Hardcoded | Provenance::UserMemory => 0,
        Provenance::Wiki { .. } => 1,
        Provenance::Inferred { .. } | Provenance::LearnedFromDialogue => 2,
    };
    edges
        .iter()
        .filter_map(|&eid| graph.get_edge(eid))
        .max_by_key(|e| rank(&e.provenance))
        .map(|e| &e.provenance)
}

fn hedge_prefix(graph: &KnowledgeGraph, edges: &[EdgeId]) -> String {
    match weakest_provenance(graph, edges) {
        Some(Provenance::Wiki { .. }) => "Судя по статье, ".into(),
        Some(Provenance::UserMemory) => "Я помню, что ".into(),
        Some(Provenance::Inferred { .. }) | Some(Provenance::LearnedFromDialogue) => "Похоже, ".into(),
        _ => String::new(),
    }
}

fn check_repeat(content: &str, recent: &[String]) -> bool {
    let fp = normalize_text(content);
    if fp.is_empty() {
        return false;
    }
    recent.iter().any(|r| normalize_text(r) == fp)
}

#[allow(clippy::too_many_arguments)]
fn finish(
    state: &mut NlgState,
    graph: &KnowledgeGraph,
    query: &SreQuery,
    neutral: String,
    confidence: f32,
    used_nodes: Vec<NodeId>,
    used_edges: Vec<EdgeId>,
    mut trace: Vec<TraceStep>,
) -> Result<GeneratedText, HallucinationRefusal> {
    let min_confidence = if query.act == SpeechAct::AnswerWhy { 0.65 } else { 0.5 };
    if confidence < min_confidence {
        return Err(HallucinationRefusal::LowConfidence { conf: confidence });
    }
    let mut content = capitalize(&neutral);
    if confidence < 0.65 {
        let hedge = hedge_prefix(graph, &used_edges);
        if !hedge.is_empty() {
            content = format!("{}{}", hedge, lower_first(&content));
        }
    }
    content = apply_style(&content, query.style);
    if check_repeat(&content, &query.recent_assistant) {
        return Err(HallucinationRefusal::RepeatLast);
    }
    trace.push(TraceStep {
        rule: RuleId::PredicateLexicon,
        edge: used_edges.first().copied(),
        node: used_nodes.first().copied(),
        text_ru: format!("Собрано предложение по {} рёбрам графа", used_edges.len()),
        confidence_before: confidence,
        confidence_after: confidence,
    });
    state.last_style = query.style;
    let mut sources: Vec<u64> = Vec::new();
    for node in used_nodes {
        let canon = graph.canonical(node);
        if !sources.contains(&canon) {
            sources.push(canon);
        }
    }
    let _ = SentencePlan {
        subject: query.subject,
        predicate: query.relation_hint.unwrap_or(RelationType::RelatedTo),
        object: query.object.map(PlanObject::Node).unwrap_or(PlanObject::Literal(String::new())),
        clauses: Vec::new(),
        intent: query.act,
        style: query.style,
        confidence,
        used_nodes: sources.clone(),
        used_edges: used_edges.clone(),
        is_followup: query.is_followup,
        trace: trace.clone(),
    };
    Ok(GeneratedText {
        content,
        style: query.style,
        sources,
        confidence,
        trace_steps: trace,
    })
}

pub fn synthesize(
    graph: &KnowledgeGraph,
    query: &SreQuery,
    state: &mut NlgState,
    _now_ts: i64,
) -> Result<GeneratedText, HallucinationRefusal> {
    let subject = graph.canonical(query.subject);
    let object = query.object.map(|o| graph.canonical(o));
    if query.is_followup {
        if let Some(last) = query.last_topic {
            if graph.canonical(last) != subject && object.map(|o| o != graph.canonical(last)).unwrap_or(false) && graph.canonical(last) != object.unwrap_or(subject) {
                // follow-up тема не совпала ни с субъектом, ни с объектом: вызывающий решает Clarify.
                // Не отказываем жёстко, если есть прямой путь ниже — это проверяется там.
                let _ = last;
            }
        }
    }
    match query.act {
        SpeechAct::AnswerWhy => synthesize_why(graph, query, state, subject, object),
        SpeechAct::Assert => synthesize_assert(graph, query, state, subject, object),
        SpeechAct::Explain | SpeechAct::AnswerHow | SpeechAct::Contrast | SpeechAct::Clarify => {
            Err(HallucinationRefusal::UnsupportedAct)
        }
    }
}

fn synthesize_why(
    graph: &KnowledgeGraph,
    query: &SreQuery,
    state: &mut NlgState,
    subject: NodeId,
    object: Option<NodeId>,
) -> Result<GeneratedText, HallucinationRefusal> {
    let Some(stimulus) = object else {
        return Err(HallucinationRefusal::NoPath {
            from: subject,
            to: subject,
        });
    };
    let mut trace = query.resolve_steps.clone();
    // Прямой путь стимул → субъект по Startles/Causes.
    let mut memo: HashMap<NodeId, NodeId> = HashMap::new();
    if let Some((path, edges, conf)) = graph.find_path_memo(
        stimulus,
        subject,
        &[RelationType::Startles, RelationType::Causes, RelationType::FearedBy],
        3,
        &mut memo,
    ) {
        if edges.is_empty() {
            return Err(HallucinationRefusal::NoCausalSupport);
        }
        let first_rel = graph
            .get_edge(edges[0])
            .map(|e| e.relation)
            .unwrap_or(RelationType::Startles);
        let mut rendered = if first_rel == RelationType::FearedBy {
            render_relation(state, graph, subject, RelationType::FearedBy, stimulus, query.style)
        } else {
            render_relation(state, graph, stimulus, RelationType::Startles, subject, query.style)
        };
        let mut total_conf = conf;
        let mut used_edges = edges.clone();
        let mut used_nodes = path.clone();
        // Причинный придаток: исходящее Causes от стимула.
        let cause_edge = graph
            .neighbors(stimulus)
            .into_iter()
            .filter(|(_, rel, _)| *rel == RelationType::Causes)
            .max_by(|a, b| {
                let wa = graph.get_edge(a.0).map(|e| e.weight).unwrap_or(0.0);
                let wb = graph.get_edge(b.0).map(|e| e.weight).unwrap_or(0.0);
                wa.partial_cmp(&wb).unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some((ceid, _, ctarget)) = cause_edge {
            if let Some(ce) = graph.get_edge(ceid) {
                rendered.push_str(&format!(
                    ", потому что из-за него возникает {}",
                    label_nom(graph, ctarget)
                ));
                total_conf *= ce.weight;
                if !used_edges.contains(&ceid) {
                    used_edges.push(ceid);
                }
                if !used_nodes.contains(&ctarget) {
                    used_nodes.push(ctarget);
                }
            }
        }
        trace.push(TraceStep {
            rule: RuleId::TransitivePath,
            edge: edges.first().copied(),
            node: Some(subject),
            text_ru: format!(
                "Причина найдена в графе: {} → {}",
                label_nom(graph, stimulus),
                label_acc(graph, subject)
            ),
            confidence_before: 1.0,
            confidence_after: total_conf,
        });
        return finish(state, graph, query, rendered, total_conf, used_nodes, used_edges, trace);
    }
    // Обратное ребро FearedBy субъект → стимул.
    let feared = graph
        .neighbors(subject)
        .into_iter()
        .find(|(_, rel, target)| *rel == RelationType::FearedBy && graph.canonical(*target) == stimulus);
    if let Some((eid, _, _)) = feared {
        let w = graph.get_edge(eid).map(|e| e.weight).unwrap_or(0.0);
        let rendered = render_relation(state, graph, subject, RelationType::FearedBy, stimulus, query.style);
        trace.push(TraceStep {
            rule: RuleId::PredicateLexicon,
            edge: Some(eid),
            node: Some(stimulus),
            text_ru: format!("{} боится {}", label_nom(graph, subject), label_gen(graph, stimulus)),
            confidence_before: 1.0,
            confidence_after: w,
        });
        return finish(state, graph, query, rendered, w, vec![subject, stimulus], vec![eid], trace);
    }
    Err(HallucinationRefusal::NoCausalSupport)
}

fn synthesize_assert(
    graph: &KnowledgeGraph,
    query: &SreQuery,
    state: &mut NlgState,
    subject: NodeId,
    object: Option<NodeId>,
) -> Result<GeneratedText, HallucinationRefusal> {
    let Some(object) = object else {
        return Err(HallucinationRefusal::NoPath {
            from: subject,
            to: subject,
        });
    };
    let mut trace = query.resolve_steps.clone();
    // Сравнение по hint: GreaterThan/LessThan цепочка.
    if let Some(hint) = query.relation_hint.filter(|r| matches!(r, RelationType::GreaterThan | RelationType::LessThan)) {
        let mut memo: HashMap<NodeId, NodeId> = HashMap::new();
        let Some((path, edges, conf)) = graph.find_path_memo(subject, object, &[hint], 6, &mut memo) else {
            return Err(HallucinationRefusal::NoPath {
                from: subject,
                to: object,
            });
        };
        if edges.is_empty() {
            return Err(HallucinationRefusal::NoPath {
                from: subject,
                to: object,
            });
        }
        let word = if hint == RelationType::GreaterThan { "больше" } else { "меньше" };
        let mut rendered = format!(
            "{} {}, чем {}",
            label_nom(graph, subject),
            word,
            label_nom(graph, object)
        );
        if path.len() > 2 {
            let chain: Vec<String> = path.iter().map(|&id| label_nom(graph, id)).collect();
            rendered.push_str(&format!(", потому что {}", chain.join(" > ")));
        }
        trace.push(TraceStep {
            rule: RuleId::TransitivePath,
            edge: edges.first().copied(),
            node: Some(object),
            text_ru: format!(
                "Транзитивная цепочка из {} шагов: {}",
                edges.len(),
                path.iter().map(|&id| label_nom(graph, id)).collect::<Vec<_>>().join(" → ")
            ),
            confidence_before: 1.0,
            confidence_after: conf,
        });
        return finish(state, graph, query, rendered, conf, path, edges, trace);
    }

    // Прямые рёбра субъект → объект.
    let direct: Vec<(EdgeId, RelationType, f32)> = graph
        .neighbors(subject)
        .into_iter()
        .filter(|(_, rel, target)| {
            graph.canonical(*target) == object
                && !matches!(rel, RelationType::MentionedWith | RelationType::SameAs)
        })
        .filter_map(|(eid, rel, _)| graph.get_edge(eid).map(|e| (eid, rel, e.weight)))
        .collect();
    let has_likes = direct.iter().any(|(_, rel, _)| *rel == RelationType::Likes);
    let has_dislikes = direct.iter().any(|(_, rel, _)| *rel == RelationType::Dislikes);
    if has_likes && has_dislikes {
        let conf = direct
            .iter()
            .map(|(_, _, w)| *w)
            .fold(1.0f32, |a, w| a * w)
            .min(0.9);
        let obj = label_nom(graph, object);
        let content = if is_user_node(graph, subject) {
            format!(
                "Ты говорил, что любишь {}, но и что он тебе не нравится, — уточни, пожалуйста?",
                obj
            )
        } else {
            format!(
                "{} одновременно нравится и не нравится {}, — уточни, пожалуйста?",
                label_nom(graph, subject),
                obj
            )
        };
        trace.push(TraceStep {
            rule: RuleId::ContradictionGuard,
            edge: direct.first().map(|d| d.0),
            node: Some(object),
            text_ru: "В графе есть и Likes, и Dislikes на один объект — утверждение заменено уточнением".into(),
            confidence_before: 1.0,
            confidence_after: conf,
        });
        if check_repeat(&content, &query.recent_assistant) {
            return Err(HallucinationRefusal::RepeatLast);
        }
        state.last_style = query.style;
        return Ok(GeneratedText {
            content: capitalize(&content),
            style: query.style,
            sources: vec![subject, object],
            confidence: conf,
            trace_steps: trace,
        });
    }
    if direct.is_empty() {
        // Ребро наоборот (входящее к субъекту): напр. CreatedBy хранится объект→создатель уже верно;
        // для остальных инверсия рендерится через прямое входящее отношение.
        let incoming = graph
            .neighbors_in(subject)
            .into_iter()
            .find(|(_, rel, src)| graph.canonical(*src) == object && !matches!(rel, RelationType::MentionedWith | RelationType::SameAs));
        if let Some((eid, rel, _src)) = incoming {
            if rel == RelationType::Startles {
                let w = graph.get_edge(eid).map(|e| e.weight).unwrap_or(0.0);
                let rendered = render_relation(state, graph, object, rel, subject, query.style);
                trace.push(TraceStep {
                    rule: RuleId::PredicateLexicon,
                    edge: Some(eid),
                    node: Some(object),
                    text_ru: format!("{} пугает {}", label_nom(graph, object), label_acc(graph, subject)),
                    confidence_before: 1.0,
                    confidence_after: w,
                });
                return finish(state, graph, query, rendered, w, vec![object, subject], vec![eid], trace);
            }
        }
        return Err(HallucinationRefusal::NoPath {
            from: subject,
            to: object,
        });
    }
    if direct.iter().all(|(_, rel, _)| *rel == RelationType::MentionedWith) {
        return Err(HallucinationRefusal::WeakEdgeOnly);
    }
    let (eid, relation, weight) = direct
        .into_iter()
        .max_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();
    let edge = graph.get_edge(eid);
    if let Some(e) = edge {
        if e.status != EdgeStatus::Active {
            return Err(HallucinationRefusal::StaleEdges);
        }
        if e.valid_until.map(|vu| vu < 0).unwrap_or(false) {
            return Err(HallucinationRefusal::StaleEdges);
        }
    }
    let rendered = render_relation(state, graph, subject, relation, object, query.style);
    trace.push(TraceStep {
        rule: RuleId::PredicateLexicon,
        edge: Some(eid),
        node: Some(object),
        text_ru: format!(
            "Прямое ребро {:?}: {} → {}",
            relation,
            label_nom(graph, subject),
            label_nom(graph, object)
        ),
        confidence_before: 1.0,
        confidence_after: weight,
    });
    finish(state, graph, query, rendered, weight, vec![subject, object], vec![eid], trace)
}
