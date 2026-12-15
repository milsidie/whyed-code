use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use super::trace::{ReasoningTrace, RuleId, TraceStep};
use crate::models::data::Intent;
use crate::models::learning::{contains_pii_patterns, hash_text, normalize_text, now_unix, LearnedStore};
use crate::models::memory::UserMemory;
use crate::models::small::text::features;
use crate::models::small::wiki_query::{
    edit_distance, is_detail_stop_word, wiki_norm_tokens, wiki_original_tokens,
};
use crate::models::wikipedia::text::{consonant_stem, excluded_heading, split_sentences};
use crate::models::wikipedia::WikiArticle;

pub type NodeId = u64;
pub type EdgeId = u64;
pub type TripleKey = (NodeId, RelationType, NodeId, bool, String);

pub const MAX_NODES: usize = 20_000;
pub const MAX_EDGES: usize = 40_000;
pub const MAX_ALIASES_PER_NODE: usize = 16;
pub const MAX_INGESTED_SENTENCES: usize = 5_000;
pub const MAX_TRIPLETS_PER_ARTICLE: usize = 200;
pub const MAX_TRIPLETS_PER_SENTENCE: usize = 3;
pub const WIKI_SOFT_TTL_SECS: i64 = 90 * 24 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeKind {
    Entity,
    Concept,
    User,
    Person,
    Pet,
    Place,
    Topic,
    Value,
    UserFact,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Provenance {
    Hardcoded,
    Wiki { title: String, url: String },
    UserMemory,
    LearnedFromDialogue,
    Inferred { rule: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub key_hash: u64,
    pub dedup_key: String,
    pub label: String,
    pub aliases: Vec<String>,
    pub kind: NodeKind,
    pub confidence: f32,
    pub support: u32,
    pub created_at: i64,
    pub last_updated: i64,
    pub provenance: Provenance,
    pub attrs: BTreeMap<String, JsonValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RelationType {
    IsA,
    HasProperty,
    LocatedIn,
    Likes,
    Dislikes,
    Owns,
    HasPet,
    PartOf,
    HasPart,
    CreatedBy,
    UsedFor,
    Eats,
    Startles,
    FearedBy,
    Causes,
    CausedBy,
    Before,
    After,
    GreaterThan,
    LessThan,
    Equal,
    SameAs,
    MentionedWith,
    InterestedIn,
    RelatedTo,
}

impl RelationType {
    pub fn inverse(self) -> Option<Self> {
        Some(match self {
            RelationType::HasPart => RelationType::PartOf,
            RelationType::PartOf => RelationType::HasPart,
            RelationType::Causes => RelationType::CausedBy,
            RelationType::CausedBy => RelationType::Causes,
            RelationType::GreaterThan => RelationType::LessThan,
            RelationType::LessThan => RelationType::GreaterThan,
            RelationType::Before => RelationType::After,
            RelationType::After => RelationType::Before,
            RelationType::Startles => RelationType::FearedBy,
            RelationType::FearedBy => RelationType::Startles,
            _ => return None,
        })
    }
    pub fn canonical(self) -> Self {
        match self {
            RelationType::HasPet => RelationType::Owns,
            other => other,
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "IsA" => RelationType::IsA,
            "HasProperty" => RelationType::HasProperty,
            "LocatedIn" => RelationType::LocatedIn,
            "Likes" => RelationType::Likes,
            "Dislikes" => RelationType::Dislikes,
            "Owns" | "HasPet" => RelationType::Owns,
            "PartOf" => RelationType::PartOf,
            "HasPart" => RelationType::HasPart,
            "CreatedBy" => RelationType::CreatedBy,
            "UsedFor" => RelationType::UsedFor,
            "Eats" => RelationType::Eats,
            "Startles" => RelationType::Startles,
            "FearedBy" => RelationType::FearedBy,
            "Causes" => RelationType::Causes,
            "CausedBy" => RelationType::CausedBy,
            "Before" => RelationType::Before,
            "After" => RelationType::After,
            "GreaterThan" => RelationType::GreaterThan,
            "LessThan" => RelationType::LessThan,
            "Equal" => RelationType::Equal,
            "SameAs" => RelationType::SameAs,
            "MentionedWith" => RelationType::MentionedWith,
            "InterestedIn" => RelationType::InterestedIn,
            "RelatedTo" => RelationType::RelatedTo,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EdgeStatus {
    Active,
    Superseded { replaced_by: Option<EdgeId> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Edge {
    pub id: EdgeId,
    pub source: NodeId,
    pub target: NodeId,
    pub relation: RelationType,
    pub weight: f32,
    pub support: u32,
    pub negated: bool,
    pub provenance: Provenance,
    pub created_at: i64,
    pub updated_at: i64,
    pub valid_until: Option<i64>,
    pub status: EdgeStatus,
    pub attrs: BTreeMap<String, JsonValue>,
}

#[derive(Clone, Serialize, Deserialize)]
struct KgFile {
    version: u32,
    saved_at: i64,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    next_node_id: u64,
    next_edge_id: u64,
    ingested_sentences: Vec<String>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct ResolveCtx {
    pub kind: Option<NodeKind>,
    pub owner: Option<NodeId>,
    pub proper: bool,
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub id: NodeId,
    pub score: f32,
    pub rule: RuleId,
}

const SYNONYM_GROUPS: &[&[&str]] = &[
    &["кошка", "кот", "кошки", "коты", "кота", "кошку"],
    &["собака", "пёс", "пес", "собаки", "пса", "собаку"],
    &["автомобиль", "машина", "авто"],
    &["ребёнок", "дитя"],
    &["компьютер", "пк"],
    &["огурец", "огурцы", "огурца", "огурцов"],
];

pub(crate) fn fnv1a_u64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn norm_phrase(s: &str) -> String {
    normalize_text(s)
}

fn dedup_key(kind: NodeKind, label: &str, salt: &str) -> String {
    format!("{:?}|{}|{}", kind, norm_phrase(label), salt)
}

fn slot_of(attrs: &BTreeMap<String, JsonValue>) -> String {
    attrs
        .get("slot")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn set_attr(attrs: &mut BTreeMap<String, JsonValue>, key: &str, value: JsonValue) {
    if key.is_empty() || key.len() > 32 || !key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        return;
    }
    let value = match value {
        JsonValue::String(s) => JsonValue::String(s.chars().take(256).collect()),
        other => other,
    };
    attrs.insert(key.to_string(), value);
}

fn push_unique(map: &mut HashMap<String, Vec<NodeId>>, key: String, id: NodeId) {
    if key.is_empty() {
        return;
    }
    let v = map.entry(key).or_default();
    if !v.contains(&id) {
        v.push(id);
    }
}

fn tokens_of(norm: &str) -> Vec<String> {
    norm.split_whitespace().map(String::from).collect()
}

fn stem5_of(token: &str) -> String {
    token.chars().take(5).collect()
}

fn char_trigrams(norm: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for tok in norm.split_whitespace().filter(|t| t.chars().count() >= 3) {
        let padded: Vec<char> = std::iter::once('^')
            .chain(tok.chars())
            .chain(std::iter::once('$'))
            .collect();
        for g in padded.windows(3) {
            out.insert(g.iter().collect::<String>());
        }
    }
    out
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f32;
    let union = a.len() as f32 + b.len() as f32 - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn rough_lemma_token(word: &str) -> String {
    const ENDINGS: &[&str] = &[
        "ого", "его", "ому", "ему", "ыми", "ими", "ов", "ев", "ам", "ям", "ом", "ем", "ах", "ях",
        "ую", "ою", "ею", "ие", "ия", "ое", "ая", "яя", "ый", "ой", "ей", "ий", "ы", "и", "у", "ю",
        "а", "я", "о", "е",
    ];
    let mut best: Option<&str> = None;
    for e in ENDINGS {
        if word.len() > e.len() && word.ends_with(e) {
            let stem_len = word.len() - e.len();
            let min = if e.len() <= 2 { 4 } else { 3 };
            if stem_len >= min && best.map(|b| e.len() > b.len()).unwrap_or(true) {
                best = Some(e);
            }
        }
    }
    match best {
        Some(e) => word[..word.len() - e.len()].to_string(),
        None => word.to_string(),
    }
}

fn all_lemma_equal(a: &[String], b: &[String]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| rough_lemma_token(x) == rough_lemma_token(y))
}

fn all_stem5_equal(a: &[String], b: &[String]) -> bool {
    !a.is_empty() && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| stem5_of(x) == stem5_of(y))
}

fn all_consonant_equal(a: &[String], b: &[String]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            let (cx, cy) = (consonant_stem(x), consonant_stem(y));
            cx.chars().count() >= 3 && cx == cy
        })
}

#[derive(Clone, Debug)]
pub struct KnowledgeGraph {
    nodes: HashMap<NodeId, Node>,
    edges: HashMap<EdgeId, Edge>,
    by_dedup: HashMap<String, NodeId>,
    by_norm: HashMap<String, Vec<NodeId>>,
    by_lemma: HashMap<String, Vec<NodeId>>,
    by_stem5: HashMap<String, Vec<NodeId>>,
    by_consonant: HashMap<String, Vec<NodeId>>,
    by_trigram: HashMap<String, Vec<NodeId>>,
    out_edges: HashMap<NodeId, Vec<EdgeId>>,
    in_edges: HashMap<NodeId, Vec<EdgeId>>,
    triple: HashMap<TripleKey, EdgeId>,
    ingested_set: HashSet<String>,
    ingested_order: VecDeque<String>,
    next_node_id: u64,
    next_edge_id: u64,
    path: Option<PathBuf>,
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self {
            nodes: HashMap::new(),
            edges: HashMap::new(),
            by_dedup: HashMap::new(),
            by_norm: HashMap::new(),
            by_lemma: HashMap::new(),
            by_stem5: HashMap::new(),
            by_consonant: HashMap::new(),
            by_trigram: HashMap::new(),
            out_edges: HashMap::new(),
            in_edges: HashMap::new(),
            triple: HashMap::new(),
            ingested_set: HashSet::new(),
            ingested_order: VecDeque::new(),
            next_node_id: 1,
            next_edge_id: 1,
            path: None,
        }
    }
}

pub struct IngestReport {
    pub title_node: Option<NodeId>,
    pub inserted_edges: Vec<EdgeId>,
    pub new_sentences: usize,
}

fn is_protected_provenance(p: &Provenance) -> bool {
    matches!(p, Provenance::Hardcoded | Provenance::UserMemory)
}

impl KnowledgeGraph {
    pub fn in_memory() -> Self {
        Self::default()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }
    pub fn get_edge(&self, id: EdgeId) -> Option<&Edge> {
        self.edges.get(&id)
    }
    pub fn all_edges(&self) -> Vec<&Edge> {
        let mut edges: Vec<&Edge> = self.edges.values().collect();
        edges.sort_by_key(|e| e.id);
        edges
    }
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    fn alloc_node(&mut self) -> NodeId {
        let id = self.next_node_id.max(1);
        self.next_node_id = id + 1;
        id
    }
    fn alloc_edge(&mut self) -> EdgeId {
        let id = self.next_edge_id.max(1);
        self.next_edge_id = id + 1;
        id
    }

    fn index_node(&mut self, id: NodeId) {
        let mut phrases: Vec<String> = Vec::new();
        if let Some(n) = self.nodes.get(&id) {
            phrases.push(n.label.clone());
            phrases.extend(n.aliases.iter().cloned());
        }
        for phrase in phrases {
            let norm = norm_phrase(&phrase);
            push_unique(&mut self.by_norm, norm.clone(), id);
            for f in features(&phrase) {
                if let Some(stem) = f.strip_prefix("w:") {
                    push_unique(&mut self.by_stem5, stem.to_string(), id);
                }
            }
            for tok in tokens_of(&norm) {
                push_unique(&mut self.by_lemma, rough_lemma_token(&tok), id);
                let cons = consonant_stem(&tok);
                if cons.chars().count() >= 3 {
                    push_unique(&mut self.by_consonant, cons, id);
                }
                if tok.chars().count() >= 3 {
                    for g in char_trigrams(&tok) {
                        push_unique(&mut self.by_trigram, g, id);
                    }
                }
            }
        }
    }

    pub fn add_alias(&mut self, id: NodeId, alias: &str) -> bool {
        let alias = alias.split_whitespace().collect::<Vec<_>>().join(" ");
        if alias.is_empty() || alias.chars().count() > 120 {
            return false;
        }
        let alias_norm = norm_phrase(&alias);
        {
            let Some(node) = self.nodes.get_mut(&id) else {
                return false;
            };
            if node.aliases.len() >= MAX_ALIASES_PER_NODE {
                return false;
            }
            if norm_phrase(&node.label) == alias_norm
                || node.aliases.iter().any(|a| norm_phrase(a) == alias_norm)
            {
                return false;
            }
            node.aliases.push(alias);
            node.last_updated = now_unix();
        }
        self.index_node(id);
        true
    }

    fn touch_node(&mut self, id: NodeId, confidence: f32) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.confidence = n.confidence.max(confidence.clamp(0.0, 1.0));
            n.support += 1;
            n.last_updated = now_unix();
        }
    }

    pub fn set_node_attr(&mut self, id: NodeId, key: &str, value: JsonValue) {
        if let Some(n) = self.nodes.get_mut(&id) {
            set_attr(&mut n.attrs, key, value);
            n.last_updated = now_unix();
        }
    }

    pub fn user_node(&self) -> Option<NodeId> {
        self.by_dedup
            .get(&dedup_key(NodeKind::User, "пользователь", ""))
            .copied()
    }

    fn ensure_user(&mut self) -> Option<NodeId> {
        self.intern_node(
            "пользователь",
            NodeKind::User,
            1.0,
            Provenance::UserMemory,
        )
    }

    fn has_active_edge(&self, from: NodeId, relation: RelationType, to: NodeId) -> bool {
        self.out_edges
            .get(&from)
            .map(|ids| {
                ids.iter().any(|&eid| {
                    self.edges
                        .get(&eid)
                        .map(|e| {
                            e.relation == relation && e.target == to && e.status == EdgeStatus::Active
                        })
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false)
    }

    fn compatible(candidate: NodeKind, ctx: &ResolveCtx) -> bool {
        match ctx.kind {
            None => true,
            Some(k) => candidate == k,
        }
    }

    fn is_better(&self, cand: &Resolved, best: &Resolved) -> bool {
        const EPS: f32 = 1e-6;
        if (cand.score - best.score).abs() > EPS {
            return cand.score > best.score;
        }
        let cc = self.nodes.get(&cand.id).map(|n| n.confidence).unwrap_or(0.0);
        let bc = self.nodes.get(&best.id).map(|n| n.confidence).unwrap_or(0.0);
        if (cc - bc).abs() > EPS {
            return cc > bc;
        }
        cand.id < best.id
    }

    pub fn resolve(&self, label: &str, ctx: &ResolveCtx) -> Option<Resolved> {
        let norm = norm_phrase(label);
        if norm.is_empty() {
            return None;
        }
        let toks = tokens_of(&norm);
        if let Some(owner) = ctx.owner {
            if let Some(n) = self.nodes.get(&owner) {
                if n.attrs
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(norm_phrase)
                    == Some(norm.clone())
                {
                    return Some(Resolved {
                        id: owner,
                        score: 1.0,
                        rule: RuleId::MemorySlot,
                    });
                }
            }
        }
        let mut best: Option<Resolved> = None;
        if let Some(ids) = self.by_norm.get(&norm) {
            for &id in ids {
                let Some(n) = self.nodes.get(&id) else { continue };
                if !Self::compatible(n.kind, ctx) {
                    continue;
                }
                let rule = if norm_phrase(&n.label) == norm {
                    RuleId::ExactLabel
                } else {
                    RuleId::Alias
                };
                let r = Resolved { id, score: 1.0, rule };
                match &best {
                    None => best = Some(r),
                    Some(b) if self.is_better(&r, b) => best = Some(r),
                    _ => {}
                }
            }
        }
        if matches!(best, Some(Resolved { score, .. }) if score >= 1.0) {
            return best;
        }
        let mut cand_ids: HashSet<NodeId> = HashSet::new();
        if let Some(first) = toks.first() {
            for key in [stem5_of(first), rough_lemma_token(first), consonant_stem(first)] {
                if let Some(ids) = self.by_stem5.get(&key) {
                    cand_ids.extend(ids.iter().copied());
                }
                if let Some(ids) = self.by_lemma.get(&key) {
                    cand_ids.extend(ids.iter().copied());
                }
                if let Some(ids) = self.by_consonant.get(&key) {
                    cand_ids.extend(ids.iter().copied());
                }
            }
            for g in char_trigrams(first) {
                if let Some(ids) = self.by_trigram.get(&g) {
                    cand_ids.extend(ids.iter().copied());
                }
            }
        }
        let mut cand_ids: Vec<NodeId> = cand_ids.into_iter().collect();
        cand_ids.sort_unstable();
        cand_ids.truncate(64);
        let qgrams = char_trigrams(&norm);
        for id in cand_ids {
            let Some(n) = self.nodes.get(&id) else { continue };
            if !Self::compatible(n.kind, ctx) {
                continue;
            }
            let cnorm = norm_phrase(&n.label);
            let ctoks = tokens_of(&cnorm);
            let (score, rule): (f32, RuleId) = if all_lemma_equal(&toks, &ctoks) {
                (0.92, RuleId::Lemma)
            } else if all_stem5_equal(&toks, &ctoks) {
                (0.88, RuleId::Stem5)
            } else if all_consonant_equal(&toks, &ctoks) {
                (0.82, RuleId::ConsonantStem)
            } else {
                let tj = jaccard(&qgrams, &char_trigrams(&cnorm));
                let edit_ok = toks.len() == 1
                    && ctoks.len() == 1
                    && toks[0].chars().count() >= 5
                    && ctoks[0].chars().count() >= 5
                    && edit_distance(&toks[0], &ctoks[0]) <= 1;
                if tj >= 0.6 && (!edit_ok || tj >= 0.75) {
                    (tj, RuleId::Trigram)
                } else if edit_ok {
                    (0.75, RuleId::EditDistance)
                } else {
                    continue;
                }
            };
            if ctx.proper
                && matches!(
                    n.kind,
                    NodeKind::Pet | NodeKind::Person | NodeKind::User | NodeKind::Entity
                )
                && matches!(rule, RuleId::Trigram | RuleId::EditDistance)
            {
                let allowed = ctx
                    .owner
                    .map(|o| {
                        self.has_active_edge(o, RelationType::Owns, id)
                            || self.has_active_edge(o, RelationType::RelatedTo, id)
                    })
                    .unwrap_or(false);
                if !allowed {
                    continue;
                }
            }
            let r = Resolved { id, score, rule };
            match &best {
                None => best = Some(r),
                Some(b) if self.is_better(&r, b) => best = Some(r),
                _ => {}
            }
        }
        best
    }

    pub fn resolve_with_memo(
        &self,
        label: &str,
        ctx: &ResolveCtx,
        _memo: &mut HashMap<NodeId, NodeId>,
    ) -> Option<Resolved> {
        self.resolve(label, ctx)
    }

    pub fn resolve_id(&self, label: &str, ctx: &ResolveCtx) -> Option<NodeId> {
        self.resolve(label, ctx).map(|r| r.id)
    }

    pub fn same_as_set(&self, start: NodeId) -> Vec<NodeId> {
        let mut seen: HashSet<NodeId> = HashSet::from([start]);
        let mut stack = vec![start];
        while let Some(x) = stack.pop() {
            let mut neigh: Vec<NodeId> = Vec::new();
            if let Some(ids) = self.out_edges.get(&x) {
                for &eid in ids {
                    if let Some(e) = self.edges.get(&eid) {
                        if e.relation == RelationType::SameAs
                            && e.status == EdgeStatus::Active
                            && e.weight >= 0.6
                        {
                            neigh.push(e.target);
                        }
                    }
                }
            }
            if let Some(ids) = self.in_edges.get(&x) {
                for &eid in ids {
                    if let Some(e) = self.edges.get(&eid) {
                        if e.relation == RelationType::SameAs
                            && e.status == EdgeStatus::Active
                            && e.weight >= 0.6
                        {
                            neigh.push(e.source);
                        }
                    }
                }
            }
            for y in neigh {
                if seen.insert(y) {
                    stack.push(y);
                }
            }
        }
        let mut v: Vec<NodeId> = seen.into_iter().collect();
        v.sort_unstable();
        v
    }

    pub fn canonical(&self, id: NodeId) -> NodeId {
        self.same_as_set(id).into_iter().min().unwrap_or(id)
    }

    pub fn canonical_with_memo(&self, id: NodeId, memo: &mut HashMap<NodeId, NodeId>) -> NodeId {
        if let Some(&c) = memo.get(&id) {
            return c;
        }
        let set = self.same_as_set(id);
        let canon = set.into_iter().min().unwrap_or(id);
        memo.insert(id, canon);
        canon
    }

    pub fn intern_node(
        &mut self,
        label: &str,
        kind: NodeKind,
        confidence: f32,
        provenance: Provenance,
    ) -> Option<NodeId> {
        self.intern_node_ctx(label, kind, confidence, provenance, &ResolveCtx::default(), "")
    }

    pub fn intern_node_ctx(
        &mut self,
        label: &str,
        kind: NodeKind,
        confidence: f32,
        provenance: Provenance,
        ctx: &ResolveCtx,
        salt: &str,
    ) -> Option<NodeId> {
        let display = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if display.is_empty() || display.chars().count() > 160 {
            return None;
        }
        if matches!(&provenance, Provenance::LearnedFromDialogue) && contains_pii_patterns(&display) {
            return None;
        }
        let key = dedup_key(kind, &display, salt);
        if let Some(&id) = self.by_dedup.get(&key) {
            self.touch_node(id, confidence);
            return Some(id);
        }
        if self.nodes.len() >= MAX_NODES && !matches!(kind, NodeKind::User | NodeKind::Topic) {
            return None;
        }
        let resolved = self.resolve(&display, ctx);
        if let Some(r) = resolved.as_ref().filter(|r| r.score >= 0.82) {
            let id = r.id;
            let existing = self
                .nodes
                .get(&id)
                .map(|n| n.label.clone())
                .unwrap_or_default();
            if norm_phrase(&display) != norm_phrase(&existing) {
                self.add_alias(id, &display);
            }
            self.touch_node(id, confidence);
            return Some(id);
        }
        let fuzzy = resolved.filter(|r| r.score >= 0.6);
        let id = self.alloc_node();
        let now = now_unix();
        let node = Node {
            id,
            key_hash: fnv1a_u64(&key),
            dedup_key: key.clone(),
            label: display,
            aliases: Vec::new(),
            kind,
            confidence: confidence.clamp(0.0, 1.0),
            support: 1,
            created_at: now,
            last_updated: now,
            provenance,
            attrs: BTreeMap::new(),
        };
        self.nodes.insert(id, node);
        self.by_dedup.insert(key, id);
        self.index_node(id);
        if let Some(r) = fuzzy {
            let _ = self.intern_edge(
                id,
                RelationType::SameAs,
                r.id,
                r.score,
                false,
                Provenance::Inferred {
                    rule: format!("{:?}", r.rule),
                },
                None,
                BTreeMap::new(),
            );
        }
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn intern_edge(
        &mut self,
        source: NodeId,
        relation_in: RelationType,
        target: NodeId,
        weight: f32,
        negated: bool,
        provenance: Provenance,
        valid_until: Option<i64>,
        attrs: BTreeMap<String, JsonValue>,
    ) -> Option<EdgeId> {
        if !self.nodes.contains_key(&source) || !self.nodes.contains_key(&target) {
            return None;
        }
        let relation = relation_in.canonical();
        if source == target
            && !matches!(relation, RelationType::SameAs | RelationType::MentionedWith)
        {
            return None;
        }
        if source != target
            && self.canonical(source) == self.canonical(target)
            && !matches!(relation, RelationType::SameAs | RelationType::MentionedWith)
        {
            return None;
        }
        let slot = slot_of(&attrs);
        let key: TripleKey = (source, relation, target, negated, slot);
        if let Some(&eid) = self.triple.get(&key) {
            if let Some(e) = self.edges.get_mut(&eid) {
                e.weight = 1.0 - (1.0 - e.weight) * (1.0 - weight.clamp(0.0, 1.0));
                e.support += 1;
                e.updated_at = now_unix();
                if e.status != EdgeStatus::Active {
                    e.status = EdgeStatus::Active;
                }
            }
            return Some(eid);
        }
        if self.edges.len() >= MAX_EDGES {
            return None;
        }
        let id = self.alloc_edge();
        let now = now_unix();
        let edge = Edge {
            id,
            source,
            target,
            relation,
            weight: weight.clamp(0.0, 1.0),
            support: 1,
            negated,
            provenance,
            created_at: now,
            updated_at: now,
            valid_until,
            status: EdgeStatus::Active,
            attrs,
        };
        self.edges.insert(id, edge);
        self.triple.insert(key, id);
        self.out_edges.entry(source).or_default().push(id);
        self.in_edges.entry(target).or_default().push(id);
        self.post_insert_checks(id);
        Some(id)
    }

    fn post_insert_checks(&mut self, new_id: EdgeId) {
        let (s, t, rel) = match self.edges.get(&new_id) {
            Some(e) => (e.source, e.target, e.relation),
            None => return,
        };
        let opposite = match rel {
            RelationType::Likes => Some(RelationType::Dislikes),
            RelationType::Dislikes => Some(RelationType::Likes),
            _ => None,
        };
        if let Some(opp) = opposite {
            if let Some(&oid) = self.triple.get(&(s, opp, t, false, String::new())) {
                if let Some(e) = self.edges.get_mut(&new_id) {
                    e.weight *= 0.7;
                    set_attr(&mut e.attrs, "contradicts", JsonValue::from(oid));
                }
                if let Some(e) = self.edges.get_mut(&oid) {
                    e.weight *= 0.7;
                    set_attr(&mut e.attrs, "contradicts", JsonValue::from(new_id));
                }
            }
        }
        if let Some(inv) = rel.inverse() {
            if let Some(&oid) = self.triple.get(&(t, inv, s, false, String::new())) {
                if let Some(e) = self.edges.get_mut(&new_id) {
                    e.weight *= 0.5;
                }
                if let Some(e) = self.edges.get_mut(&oid) {
                    e.weight *= 0.5;
                }
            }
        }
    }

    pub fn intern_slot_edge(
        &mut self,
        user: NodeId,
        slot: &str,
        relation: RelationType,
        value: NodeId,
        weight: f32,
    ) -> Option<EdgeId> {
        let mut attrs = BTreeMap::new();
        set_attr(&mut attrs, "slot", JsonValue::String(slot.to_string()));
        let eid = self.intern_edge(
            user,
            relation,
            value,
            weight,
            false,
            Provenance::UserMemory,
            None,
            attrs,
        )?;
        let old: Vec<EdgeId> = self
            .out_edges
            .get(&user)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|&x| {
                x != eid
                    && self
                        .edges
                        .get(&x)
                        .map(|e| e.status == EdgeStatus::Active && slot_of(&e.attrs) == slot)
                        .unwrap_or(false)
            })
            .collect();
        for x in old {
            if let Some(e) = self.edges.get_mut(&x) {
                e.status = EdgeStatus::Superseded {
                    replaced_by: Some(eid),
                };
            }
        }
        Some(eid)
    }

    fn intern_slot(
        &mut self,
        user: NodeId,
        slot: &str,
        relation: RelationType,
        value_label: &str,
        kind: NodeKind,
        weight: f32,
    ) -> Option<EdgeId> {
        let ctx = ResolveCtx {
            kind: Some(kind),
            owner: Some(user),
            proper: kind == NodeKind::Place,
        };
        let value =
            self.intern_node_ctx(value_label, kind, weight, Provenance::UserMemory, &ctx, "")?;
        self.intern_slot_edge(user, slot, relation, value, weight)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_triplet(
        &mut self,
        subject: &str,
        relation: RelationType,
        object: &str,
        kind_s: NodeKind,
        kind_o: NodeKind,
        weight: f32,
        provenance: Provenance,
        valid_until: Option<i64>,
    ) -> Option<EdgeId> {
        let proper = |s: &str| s.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
        let s = self.intern_node_ctx(
            subject,
            kind_s,
            weight,
            provenance.clone(),
            &ResolveCtx {
                kind: Some(kind_s),
                owner: None,
                proper: proper(subject),
            },
            "",
        )?;
        let o = self.intern_node_ctx(
            object,
            kind_o,
            weight,
            provenance.clone(),
            &ResolveCtx {
                kind: Some(kind_o),
                owner: Some(s),
                proper: proper(object),
            },
            "",
        )?;
        self.intern_edge(
            s,
            relation,
            o,
            weight,
            false,
            provenance,
            valid_until,
            BTreeMap::new(),
        )
    }

    pub fn neighbors(&self, id: NodeId) -> Vec<(EdgeId, RelationType, NodeId)> {
        let mut v: Vec<(EdgeId, RelationType, NodeId)> = self
            .out_edges
            .get(&id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|&eid| {
                        self.edges
                            .get(&eid)
                            .filter(|e| e.status == EdgeStatus::Active)
                            .map(|e| (eid, e.relation, e.target))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|&(eid, _, _)| eid);
        v
    }

    pub fn neighbors_in(&self, id: NodeId) -> Vec<(EdgeId, RelationType, NodeId)> {
        let mut v: Vec<(EdgeId, RelationType, NodeId)> = self
            .in_edges
            .get(&id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|&eid| {
                        self.edges
                            .get(&eid)
                            .filter(|e| e.status == EdgeStatus::Active)
                            .map(|e| (eid, e.relation, e.source))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|&(eid, _, _)| eid);
        v
    }

    pub fn find_path(
        &self,
        from: NodeId,
        to: NodeId,
        relations: &[RelationType],
        max_depth: usize,
    ) -> Option<(Vec<NodeId>, Vec<EdgeId>, f32)> {
        let mut memo: HashMap<NodeId, NodeId> = HashMap::new();
        self.find_path_memo(from, to, relations, max_depth, &mut memo)
    }

    pub fn find_path_memo(
        &self,
        from: NodeId,
        to: NodeId,
        relations: &[RelationType],
        max_depth: usize,
        memo: &mut HashMap<NodeId, NodeId>,
    ) -> Option<(Vec<NodeId>, Vec<EdgeId>, f32)> {
        let start = self.canonical_with_memo(from, memo);
        let goal = self.canonical_with_memo(to, memo);
        if start == goal {
            return Some((vec![start], Vec::new(), 1.0));
        }
        let cap = max_depth.min(6);
        let mut visited: HashMap<NodeId, usize> = HashMap::from([(start, 0)]);
        let mut q: VecDeque<(NodeId, Vec<NodeId>, Vec<EdgeId>, f32)> =
            VecDeque::from([(start, vec![start], Vec::new(), 1.0)]);
        let mut seen_nodes = 0usize;
        while let Some((node, path, edges, conf)) = q.pop_front() {
            seen_nodes += 1;
            if seen_nodes > 512 {
                break;
            }
            if path.len() > cap {
                continue;
            }
            for equiv in self.same_as_set(node) {
                let Some(eids) = self.out_edges.get(&equiv) else {
                    continue;
                };
                for &eid in eids {
                    let Some(e) = self.edges.get(&eid) else {
                        continue;
                    };
                    if e.status != EdgeStatus::Active
                        || !relations.contains(&e.relation.canonical())
                    {
                        continue;
                    }
                    let nxt = self.canonical_with_memo(e.target, memo);
                    if nxt == node {
                        continue;
                    }
                    let depth = path.len();
                    if visited.get(&nxt).map(|&d| d <= depth).unwrap_or(false) {
                        continue;
                    }
                    let (mut np, mut ne) = (path.clone(), edges.clone());
                    np.push(nxt);
                    ne.push(eid);
                    let nc = conf * e.weight;
                    if nxt == goal {
                        return Some((np, ne, nc));
                    }
                    visited.insert(nxt, depth);
                    q.push_back((nxt, np, ne, nc));
                }
            }
        }
        None
    }

    fn remove_edge(&mut self, id: EdgeId) -> bool {
        let Some(e) = self.edges.remove(&id) else {
            return false;
        };
        self.triple
            .remove(&(e.source, e.relation, e.target, e.negated, slot_of(&e.attrs)));
        if let Some(v) = self.out_edges.get_mut(&e.source) {
            v.retain(|&x| x != id);
        }
        if let Some(v) = self.in_edges.get_mut(&e.target) {
            v.retain(|&x| x != id);
        }
        true
    }

    pub fn prune_weak(
        &mut self,
        now: i64,
        _protected_nodes: &HashSet<NodeId>,
        protected_edges: &HashSet<EdgeId>,
    ) -> usize {
        let dead: Vec<EdgeId> = self
            .edges
            .values()
            .filter(|e| {
                e.status == EdgeStatus::Active
                    && !is_protected_provenance(&e.provenance)
                    && !protected_edges.contains(&e.id)
            })
            .filter(|e| {
                e.weight < 0.1 || e.valid_until.map(|vu| vu < now).unwrap_or(false)
            })
            .map(|e| e.id)
            .collect();
        let n = dead.len();
        for id in dead {
            self.remove_edge(id);
        }
        n
    }

    pub fn from_intents(&mut self, intents: &[Intent]) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for it in intents {
            for ex in it.examples {
                *counts.entry(norm_phrase(ex)).or_insert(0) += 1;
            }
        }
        for it in intents {
            let Some(topic) = self.intern_node(it.name, NodeKind::Topic, 1.0, Provenance::Hardcoded)
            else {
                continue;
            };
            self.set_node_attr(topic, "intent", JsonValue::String(it.name.to_string()));
            self.set_node_attr(
                topic,
                "example_count",
                JsonValue::from(it.examples.len()),
            );
            if it.name == "fallback" {
                self.set_node_attr(topic, "priority", JsonValue::String("last".into()));
            }
            for ex in it.examples {
                if counts.get(&norm_phrase(ex)) == Some(&1)
                    && tokens_of(&norm_phrase(ex)).len() <= 4
                {
                    self.add_alias(topic, ex);
                }
            }
        }
        self.seed_synonym_groups();
        self.seed_hardcoded_knowledge();
    }

    fn seed_synonym_groups(&mut self) {
        for group in SYNONYM_GROUPS {
            let Some((first, rest)) = group.split_first() else {
                continue;
            };
            let Some(id) = self.intern_node(first, NodeKind::Concept, 0.95, Provenance::Hardcoded)
            else {
                continue;
            };
            for alias in rest {
                self.add_alias(id, alias);
            }
        }
    }

    fn seed_hardcoded_knowledge(&mut self) {
        let whyed = self.intern_node("Whyed", NodeKind::Entity, 1.0, Provenance::Hardcoded);
        if let Some(w) = whyed {
            self.add_alias(w, "вайед");
            if let Some(ilya) =
                self.intern_node("Илья", NodeKind::Person, 1.0, Provenance::Hardcoded)
            {
                self.add_alias(ilya, "milsidie");
                self.add_alias(ilya, "милсиди");
                let _ = self.intern_edge(
                    w,
                    RelationType::CreatedBy,
                    ilya,
                    1.0,
                    false,
                    Provenance::Hardcoded,
                    None,
                    BTreeMap::new(),
                );
            }
            if let Some(c) = self.intern_node(
                "виртуальный собеседник",
                NodeKind::Concept,
                0.9,
                Provenance::Hardcoded,
            ) {
                let _ = self.intern_edge(
                    w,
                    RelationType::IsA,
                    c,
                    0.9,
                    false,
                    Provenance::Hardcoded,
                    None,
                    BTreeMap::new(),
                );
            }
        }
    }

    pub fn from_memory(&mut self, mem: &UserMemory) -> Option<NodeId> {
        let user = self.ensure_user()?;
        if let Some(name) = &mem.name {
            self.intern_slot(user, "name", RelationType::HasProperty, name, NodeKind::Value, 1.0);
            self.set_node_attr(user, "name", JsonValue::String(name.clone()));
        }
        if let Some(age) = mem.age {
            let unit = if (11..=14).contains(&(age % 100)) {
                "лет"
            } else if age % 10 == 1 {
                "год"
            } else if (2..=4).contains(&(age % 10)) {
                "года"
            } else {
                "лет"
            };
            if let Some(v) = self.intern_node_ctx(
                &age.to_string(),
                NodeKind::Value,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Value),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                self.set_node_attr(v, "numeric_value", JsonValue::from(age));
                self.set_node_attr(v, "unit", JsonValue::String(unit.into()));
            }
            self.intern_slot(
                user,
                "age",
                RelationType::HasProperty,
                &age.to_string(),
                NodeKind::Value,
                1.0,
            );
        }
        if let Some(loc) = &mem.location {
            let stripped = loc
                .split_whitespace()
                .skip_while(|w| matches!(norm_phrase(w).as_str(), "в" | "на" | "во"))
                .collect::<Vec<_>>()
                .join(" ");
            let place_label = if stripped.is_empty() { loc.clone() } else { stripped };
            let ctx = ResolveCtx {
                kind: Some(NodeKind::Place),
                owner: Some(user),
                proper: true,
            };
            if let Some(p) = self.intern_node_ctx(
                &place_label,
                NodeKind::Place,
                1.0,
                Provenance::UserMemory,
                &ctx,
                "",
            ) {
                self.add_alias(p, loc);
                self.intern_slot_edge(user, "location", RelationType::LocatedIn, p, 1.0);
            }
        }
        if let Some(v) = mem.occupation.as_deref() {
            self.intern_slot(user, "occupation", RelationType::IsA, v, NodeKind::Concept, 1.0);
        }
        if let Some(v) = mem.study.as_deref() {
            self.intern_slot(user, "study", RelationType::HasProperty, v, NodeKind::Concept, 1.0);
        }
        if let Some(v) = mem.birthday.as_deref() {
            self.intern_slot(user, "birthday", RelationType::HasProperty, v, NodeKind::Value, 1.0);
        }

        for like in &mem.likes {
            if let Some(o) = self.intern_node_ctx(
                like,
                NodeKind::Concept,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Concept),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                let _ = self.intern_edge(
                    user,
                    RelationType::Likes,
                    o,
                    1.0,
                    false,
                    Provenance::UserMemory,
                    None,
                    BTreeMap::new(),
                );
            }
        }
        for dislike in &mem.dislikes {
            if let Some(o) = self.intern_node_ctx(
                dislike,
                NodeKind::Concept,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Concept),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                let _ = self.intern_edge(
                    user,
                    RelationType::Dislikes,
                    o,
                    1.0,
                    false,
                    Provenance::UserMemory,
                    None,
                    BTreeMap::new(),
                );
            }
        }
        for hobby in &mem.hobbies {
            if let Some(o) = self.intern_node_ctx(
                hobby,
                NodeKind::Concept,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Concept),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                let _ = self.intern_edge(
                    user,
                    RelationType::InterestedIn,
                    o,
                    1.0,
                    false,
                    Provenance::UserMemory,
                    None,
                    BTreeMap::new(),
                );
            }
        }

        let mut unnamed_pets: HashMap<String, usize> = HashMap::new();
        for phrase in &mem.pets {
            let (species, proper) = parse_owned(phrase, pet_species_canon);
            if species.is_empty() {
                continue;
            }
            let species_id = self.intern_node_ctx(
                &species,
                NodeKind::Concept,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Concept),
                    owner: Some(user),
                    proper: false,
                },
                "",
            );
            let (label, salt) = match &proper {
                Some(p) => (p.clone(), String::new()),
                None => {
                    let n = unnamed_pets.entry(species.clone()).or_insert(0);
                    *n += 1;
                    (species.clone(), format!("unnamed:{}#{}", species, n))
                }
            };
            let pet = self.intern_node_ctx(
                &label,
                NodeKind::Pet,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Pet),
                    owner: Some(user),
                    proper: proper.is_some(),
                },
                &salt,
            );
            if let (Some(pet_id), Some(sp)) = (pet, species_id) {
                if proper.is_some() {
                    self.add_alias(pet_id, phrase);
                }
                let _ = self.intern_edge(
                    pet_id,
                    RelationType::IsA,
                    sp,
                    0.95,
                    false,
                    Provenance::UserMemory,
                    None,
                    BTreeMap::new(),
                );
                let _ = self.intern_edge(
                    user,
                    RelationType::Owns,
                    pet_id,
                    1.0,
                    false,
                    Provenance::UserMemory,
                    None,
                    BTreeMap::new(),
                );
            }
        }
        let mut unnamed_rel: HashMap<String, usize> = HashMap::new();
        for phrase in &mem.family {
            let (role, proper) = parse_owned(phrase, family_role_canon);
            if role.is_empty() {
                continue;
            }
            let (label, salt) = match &proper {
                Some(p) => (p.clone(), String::new()),
                None => {
                    let n = unnamed_rel.entry(role.clone()).or_insert(0);
                    *n += 1;
                    (role.clone(), format!("unnamed:{}#{}", role, n))
                }
            };
            if let Some(person) = self.intern_node_ctx(
                &label,
                NodeKind::Person,
                1.0,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::Person),
                    owner: Some(user),
                    proper: proper.is_some(),
                },
                &salt,
            ) {
                if proper.is_some() {
                    self.add_alias(person, phrase);
                }
                let mut attrs = BTreeMap::new();
                set_attr(&mut attrs, "role", JsonValue::String(role));
                let _ = self.intern_edge(
                    user,
                    RelationType::RelatedTo,
                    person,
                    1.0,
                    false,
                    Provenance::UserMemory,
                    None,
                    attrs,
                );
            }
        }
        for plan in &mem.plans {
            if let Some(f) = self.intern_node_ctx(
                &plan.chars().take(120).collect::<String>(),
                NodeKind::UserFact,
                0.9,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::UserFact),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                let mut attrs = BTreeMap::new();
                set_attr(&mut attrs, "slot", JsonValue::String("plan".into()));
                let _ = self.intern_edge(
                    user,
                    RelationType::HasProperty,
                    f,
                    0.9,
                    false,
                    Provenance::UserMemory,
                    None,
                    attrs,
                );
            }
        }
        for fact in &mem.facts {
            if let Some(f) = self.intern_node_ctx(
                &fact.chars().take(120).collect::<String>(),
                NodeKind::UserFact,
                0.9,
                Provenance::UserMemory,
                &ResolveCtx {
                    kind: Some(NodeKind::UserFact),
                    owner: Some(user),
                    proper: false,
                },
                "",
            ) {
                let mut attrs = BTreeMap::new();
                set_attr(&mut attrs, "slot", JsonValue::String("fact".into()));
                let _ = self.intern_edge(
                    user,
                    RelationType::HasProperty,
                    f,
                    0.9,
                    false,
                    Provenance::UserMemory,
                    None,
                    attrs,
                );
            }
        }
        Some(user)
    }

    pub fn rebuild_from_memory(&mut self, mem: &UserMemory) -> Option<NodeId> {
        let user = self.ensure_user()?;
        let old: Vec<EdgeId> = self
            .out_edges
            .get(&user)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|&x| {
                self.edges
                    .get(&x)
                    .map(|e| e.status == EdgeStatus::Active && matches!(e.provenance, Provenance::UserMemory))
                    .unwrap_or(false)
            })
            .collect();
        for x in old {
            if let Some(e) = self.edges.get_mut(&x) {
                e.status = EdgeStatus::Superseded { replaced_by: None };
            }
        }
        if mem.name.is_none() {
            if let Some(n) = self.nodes.get_mut(&user) {
                n.attrs.remove("name");
            }
        }
        self.from_memory(mem)
    }

    pub fn note_learned_example(&mut self, intent_name: &str) {
        if let Some(topic) = self
            .by_dedup
            .get(&dedup_key(NodeKind::Topic, intent_name, ""))
            .copied()
        {
            let cur = self
                .nodes
                .get(&topic)
                .and_then(|n| n.attrs.get("learned_support"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            self.set_node_attr(topic, "learned_support", JsonValue::from(cur + 1));
        }
    }

    pub fn learned_support_total(&self) -> u64 {
        self.nodes
            .values()
            .filter(|n| n.kind == NodeKind::Topic)
            .filter_map(|n| n.attrs.get("learned_support").and_then(|v| v.as_u64()))
            .sum()
    }

    pub fn reset_learned_support(&mut self) {
        let topics: Vec<NodeId> = self
            .nodes
            .values()
            .filter(|n| n.kind == NodeKind::Topic)
            .map(|n| n.id)
            .collect();
        for id in topics {
            self.set_node_attr(id, "learned_support", JsonValue::from(0u64));
        }
    }

    pub fn ingest_wiki_article(
        &mut self,
        article: &WikiArticle,
        selected: &[String],
    ) -> IngestReport {
        let prov = || Provenance::Wiki {
            title: article.title.clone(),
            url: article.url.clone(),
        };
        let title_ctx = ResolveCtx {
            kind: Some(NodeKind::Entity),
            owner: None,
            proper: true,
        };
        let title_id =
            self.intern_node_ctx(&article.title, NodeKind::Entity, 0.9, prov(), &title_ctx, "");
        let mut report = IngestReport {
            title_node: title_id,
            inserted_edges: Vec::new(),
            new_sentences: 0,
        };
        let Some(title_id) = title_id else {
            return report;
        };
        let mut budget = MAX_TRIPLETS_PER_ARTICLE;
        for sentence in selected.iter().take(20) {
            let fp = norm_phrase(sentence);
            if fp.is_empty() || self.ingested_set.contains(&fp) {
                continue;
            }
            if self.ingested_order.len() >= MAX_INGESTED_SENTENCES {
                if let Some(old) = self.ingested_order.pop_front() {
                    self.ingested_set.remove(&old);
                }
            }
            self.ingested_order.push_back(fp.clone());
            self.ingested_set.insert(fp);
            report.new_sentences += 1;
            let heading = find_heading(article, sentence);
            if excluded_heading(&heading) {
                continue;
            }
            if !heading.is_empty() && norm_phrase(&heading) != norm_phrase(&article.title) {
                if let Some(hid) = self.intern_node_ctx(
                    &heading,
                    NodeKind::Topic,
                    0.6,
                    prov(),
                    &ResolveCtx {
                        kind: Some(NodeKind::Topic),
                        owner: Some(title_id),
                        proper: false,
                    },
                    "",
                ) {
                    let vu = now_unix() + WIKI_SOFT_TTL_SECS;
                    let mut attrs = BTreeMap::new();
                    set_attr(&mut attrs, "heading", JsonValue::String(heading.clone()));
                    if let Some(eid) = self.intern_edge(
                        title_id,
                        RelationType::MentionedWith,
                        hid,
                        0.3,
                        false,
                        prov(),
                        Some(vu),
                        attrs,
                    ) {
                        report.inserted_edges.push(eid);
                    }
                }
            }
            let mut made = 0usize;
            for t in extract_triplets(sentence, &article.title, &heading) {
                if made >= MAX_TRIPLETS_PER_SENTENCE || budget == 0 {
                    break;
                }
                let sctx = ResolveCtx {
                    kind: Some(t.subject_kind),
                    owner: Some(title_id),
                    proper: t.subject_proper,
                };
                let s_weight = if norm_phrase(&t.subject) == norm_phrase(&article.title) {
                    0.9
                } else {
                    t.weight
                };
                let Some(sid) =
                    self.intern_node_ctx(&t.subject, t.subject_kind, s_weight, prov(), &sctx, "")
                else {
                    continue;
                };
                let octx = ResolveCtx {
                    kind: Some(t.object_kind),
                    owner: Some(sid),
                    proper: t.object_proper,
                };
                let Some(oid) =
                    self.intern_node_ctx(&t.object, t.object_kind, t.weight, prov(), &octx, "")
                else {
                    continue;
                };
                let mut attrs = t.attrs.clone();
                if !heading.is_empty() {
                    set_attr(&mut attrs, "heading", JsonValue::String(heading.clone()));
                }
                set_attr(&mut attrs, "sentence_fp", JsonValue::String(hash_text(sentence)));
                if let Some(eid) = self.intern_edge(
                    sid,
                    t.relation,
                    oid,
                    t.weight,
                    t.negated,
                    prov(),
                    None,
                    attrs,
                ) {
                    report.inserted_edges.push(eid);
                    made += 1;
                    budget -= 1;
                }
            }
            if budget == 0 {
                break;
            }
        }
        report
    }

    pub fn scrub_label(&self, id: NodeId) -> String {
        match self.nodes.get(&id) {
            None => "<missing>".into(),
            Some(n)
                if matches!(n.provenance, Provenance::UserMemory)
                    || matches!(n.kind, NodeKind::User | NodeKind::UserFact) =>
            {
                format!("<user:{:016x}>", n.key_hash)
            }
            Some(n) if contains_pii_patterns(&n.label) || n.label.chars().count() > 60 => {
                "<scrubbed>".into()
            }
            Some(n) => n.label.clone(),
        }
    }

    pub fn display_label(&self, id: NodeId) -> String {
        self.nodes
            .get(&id)
            .map(|n| n.label.clone())
            .unwrap_or_else(|| "<missing>".into())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn make_trace(
        &self,
        input: &str,
        turn: usize,
        intent: Option<String>,
        steps: Vec<TraceStep>,
        path: Vec<NodeId>,
        used_nodes: Vec<NodeId>,
        final_confidence: f32,
    ) -> ReasoningTrace {
        ReasoningTrace {
            trace_id: hash_text(&format!(
                "{}|{}|{}",
                norm_phrase(input),
                turn,
                intent.as_deref().unwrap_or("")
            )),
            turn,
            intent,
            steps,
            path,
            used_nodes,
            final_confidence: final_confidence.clamp(0.0, 1.0),
        }
    }

    pub fn append_trace_file(&self, trace: &ReasoningTrace, path: &std::path::Path) {
        #[derive(Serialize)]
        struct TraceFileEntry {
            v: u32,
            ts: i64,
            trace_id: String,
            turn: usize,
            intent: Option<String>,
            node_ids: Vec<NodeId>,
            edge_ids: Vec<EdgeId>,
            final_confidence: f32,
            scrubbed: bool,
        }
        let entry = TraceFileEntry {
            v: 1,
            ts: now_unix(),
            trace_id: trace.trace_id.clone(),
            turn: trace.turn,
            intent: trace.intent.clone(),
            node_ids: trace.used_nodes.clone(),
            edge_ids: trace.steps.iter().filter_map(|s| s.edge).collect(),
            final_confidence: trace.final_confidence,
            scrubbed: true,
        };
        let Ok(mut line) = serde_json::to_string(&entry) else {
            return;
        };
        line.push('\n');
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map(|mut h| {
                use std::io::Write;
                let _ = h.write_all(line.as_bytes());
            });
    }

    pub fn apply_feedback_to_trace(&mut self, trace: &ReasoningTrace, good: bool) {
        for step in &trace.steps {
            let Some(eid) = step.edge else { continue };
            if let Some(e) = self.edges.get_mut(&eid) {
                e.weight = if good {
                    e.weight + (1.0 - e.weight) * 0.10
                } else {
                    e.weight * 0.70
                };
                e.updated_at = now_unix();
            }
        }
    }

    pub fn path_from_learned(learned: &LearnedStore) -> Option<PathBuf> {
        if let Some(v) = std::env::var_os("WHYED_KG_PATH") {
            if !v.is_empty() {
                return Some(PathBuf::from(v));
            }
        }
        learned
            .path()
            .and_then(|p| p.parent().map(|parent| parent.join(".whyed_kg.json")))
    }

    pub fn trace_path_from_learned(_learned: &LearnedStore) -> Option<PathBuf> {
        std::env::var_os("WHYED_TRACES_PATH")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }

    pub fn load_from_learned(learned: &LearnedStore) -> Self {
        match Self::path_from_learned(learned) {
            Some(p) => Self::load_from_path(p),
            None => Self::default(),
        }
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let mut kg = Self {
            path: Some(path.clone()),
            ..Self::default()
        };
        let Ok(text) = fs::read_to_string(&path) else {
            return kg;
        };
        let Ok(file) = serde_json::from_str::<KgFile>(&text) else {
            return kg;
        };
        if file.version != 1 {
            return kg;
        }
        let mut nodes = file.nodes;
        nodes.sort_by_key(|n| n.id);
        for n in nodes {
            kg.by_dedup.insert(n.dedup_key.clone(), n.id);
            kg.nodes.insert(n.id, n);
        }
        let ids: Vec<NodeId> = kg.nodes.keys().copied().collect();
        for id in ids {
            kg.index_node(id);
        }
        let mut edges = file.edges;
        edges.sort_by_key(|e| e.id);
        for e in edges {
            if !kg.nodes.contains_key(&e.source) || !kg.nodes.contains_key(&e.target) {
                continue;
            }
            let key = (e.source, e.relation, e.target, e.negated, slot_of(&e.attrs));
            kg.out_edges.entry(e.source).or_default().push(e.id);
            kg.in_edges.entry(e.target).or_default().push(e.id);
            kg.triple.insert(key, e.id);
            kg.edges.insert(e.id, e);
        }
        kg.next_node_id = file
            .next_node_id
            .max(kg.nodes.keys().max().map(|m| m + 1).unwrap_or(1));
        kg.next_edge_id = file
            .next_edge_id
            .max(kg.edges.keys().max().map(|m| m + 1).unwrap_or(1));
        for fp in file.ingested_sentences {
            if kg.ingested_order.len() < MAX_INGESTED_SENTENCES {
                kg.ingested_order.push_back(fp.clone());
                kg.ingested_set.insert(fp);
            }
        }
        kg
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let backup = PathBuf::from(format!("{}.bak", path.display()));
        if path.exists() {
            let _ = fs::copy(path, &backup);
        }
        let mut nodes: Vec<Node> = self.nodes.values().cloned().collect();
        nodes.sort_by_key(|n| n.id);
        let mut edges: Vec<Edge> = self.edges.values().cloned().collect();
        edges.sort_by_key(|e| e.id);
        let file = KgFile {
            version: 1,
            saved_at: now_unix(),
            nodes,
            edges,
            next_node_id: self.next_node_id,
            next_edge_id: self.next_edge_id,
            ingested_sentences: self.ingested_order.iter().cloned().collect(),
        };
        let Ok(text) = serde_json::to_string(&file) else {
            return;
        };
        let pid = std::process::id();
        let tmp = PathBuf::from(format!("{}.tmp{}", path.display(), pid));
        if fs::write(&tmp, text).is_err() {
            return;
        }
        let _ = fs::rename(&tmp, path);
    }
}

pub fn pet_species_canon(norm_first: &str) -> String {
    match norm_first {
        "кот" | "кота" | "кошку" | "кошка" | "кошки" | "коты" => "кошка".into(),
        "собака" | "собаку" | "собаки" => "собака".into(),
        "пес" | "пёс" | "пса" => "собака".into(),
        "щенок" | "щенка" => "щенок".into(),
        "котенок" | "котёнок" | "котенка" => "кошка".into(),
        "хомяк" | "хомяка" => "хомяк".into(),
        "попугай" | "попугая" => "попугай".into(),
        "черепаха" | "черепаху" => "черепаха".into(),
        "кролик" | "кролика" => "кролик".into(),
        "крыса" | "крысу" => "крыса".into(),
        "мышь" | "мышку" => "мышь".into(),
        "рыбка" | "рыбку" => "рыбка".into(),
        "паук" | "паука" => "паук".into(),
        "змея" | "змею" => "змея".into(),
        "морская" => "морская ".trim().into(),
        "свинка" => "свинка".into(),
        other => rough_lemma_token(other),
    }
}

pub fn family_role_canon(norm_first: &str) -> String {
    match norm_first {
        "брат" | "брата" | "братья" => "брат".into(),
        "сестра" | "сестру" | "сестры" => "сестра".into(),
        "мама" | "маму" | "мамы" => "мама".into(),
        "папа" | "папу" | "папы" => "папа".into(),
        "сын" | "сына" => "сын".into(),
        "дочь" | "дочери" | "дочку" => "дочь".into(),
        "муж" | "мужа" => "муж".into(),
        "жена" | "жену" | "жены" => "жена".into(),
        "дедушка" | "дедушку" => "дедушка".into(),
        "бабушка" | "бабушку" => "бабушка".into(),
        "дядя" | "дядю" => "дядя".into(),
        "тетя" | "тётя" | "тетю" => "тетя".into(),
        "племянник" | "племянника" => "племянник".into(),
        "племянница" | "племянницу" => "племянница".into(),
        "родители" | "родителей" => "родители".into(),
        "друг" | "друга" => "друг".into(),
        "подруга" | "подругу" => "подруга".into(),
        "парень" | "парня" => "парень".into(),
        "девушка" | "девушку" => "девушка".into(),
        "ребенок" | "ребенка" | "ребёнок" => "ребёнок".into(),
        "дети" | "детей" => "дети".into(),
        other => rough_lemma_token(other),
    }
}

fn parse_owned(phrase: &str, canon: fn(&str) -> String) -> (String, Option<String>) {
    let orig = wiki_original_tokens(phrase);
    let norm = wiki_norm_tokens(&orig);
    let Some(first) = norm.first() else {
        return (String::new(), None);
    };
    let head = canon(first);
    if head.is_empty() {
        return (String::new(), None);
    }
    let capitalized = |i: usize| {
        orig.get(i)
            .and_then(|w| w.chars().next())
            .map(|c| c.is_uppercase())
            .unwrap_or(false)
    };
    let proper_name = |i: usize| -> Option<String> {
        let w = orig.get(i)?;
        let ok = w.chars().count() >= 2
            && w.chars().all(|c| c.is_alphabetic() || c == '-')
            && !matches!(norm.get(i).map(|s| s.as_str()), Some("зовут"));
        ok.then(|| w.clone())
    };
    if norm.get(1).map(|s| s == "зовут").unwrap_or(false) && capitalized(2) {
        if let Some(p) = proper_name(2) {
            return (head, Some(p));
        }
    }
    if capitalized(1) {
        if let Some(p) = proper_name(1) {
            return (head, Some(p));
        }
    }
    (head, None)
}

pub struct TripletCandidate {
    pub subject: String,
    pub subject_kind: NodeKind,
    pub subject_proper: bool,
    pub relation: RelationType,
    pub object: String,
    pub object_kind: NodeKind,
    pub object_proper: bool,
    pub weight: f32,
    pub negated: bool,
    pub rule: RuleId,
    pub attrs: BTreeMap<String, JsonValue>,
}

fn find_heading(article: &WikiArticle, sentence: &str) -> String {
    let fp = norm_phrase(sentence);
    for section in &article.sections {
        if excluded_heading(&section.heading) {
            continue;
        }
        for s in split_sentences(&section.text) {
            if norm_phrase(&s) == fp {
                return section.heading.clone();
            }
        }
    }
    String::new()
}

fn find_subseq(norm: &[String], pat: &[&str]) -> Option<usize> {
    if pat.is_empty() || norm.len() < pat.len() {
        return None;
    }
    (0..=norm.len() - pat.len()).find(|&i| pat.iter().enumerate().all(|(j, w)| norm[i + j] == *w))
}

fn is_pronoun_word(w: &str) -> bool {
    matches!(w, "он" | "она" | "оно" | "они" | "это" | "этот" | "эта" | "этотвид")
}

fn clean_left(orig: &[String], norm: &[String], end: usize, max: usize) -> String {
    if end == 0 {
        return String::new();
    }
    let start = end.saturating_sub(max);
    let mut toks: Vec<String> = Vec::new();
    for i in start..end {
        if !orig[i].chars().any(|c| c.is_alphanumeric()) {
            continue;
        }
        if toks.is_empty() && (is_detail_stop_word(&norm[i]) || is_pronoun_word(&norm[i])) {
            continue;
        }
        toks.push(orig[i].clone());
    }
    while toks.len() > 1 {
        let last_norm = norm_word_of(toks.last().unwrap());
        if matches!(last_norm.as_str(), "в" | "на" | "с" | "со" | "по" | "и" | "а" | "о" | "об" | "у" | "к") {
            toks.pop();
        } else {
            break;
        }
    }
    toks.join(" ")
}

fn norm_word_of(w: &str) -> String {
    w.to_lowercase().replace('ё', "е")
}

fn clean_right(orig: &[String], norm: &[String], start: usize, max: usize) -> String {
    let mut toks: Vec<String> = Vec::new();
    let mut i = start;
    while i < orig.len() && toks.len() < max {
        if !orig[i].chars().any(|c| c.is_alphanumeric()) {
            i += 1;
            continue;
        }
        let w = &norm[i];
        if toks.is_empty()
            && (is_detail_stop_word(w)
                || matches!(w.as_str(), "в" | "на" | "с" | "со" | "по" | "для" | "из"))
        {
            i += 1;
            continue;
        }
        if toks.len() >= 2
            && matches!(w.as_str(), "который" | "которая" | "которые" | "что" | "где" | "когда")
        {
            break;
        }
        if !toks.is_empty() && matches!(w.as_str(), "и" | "а" | "но") {
            break;
        }
        toks.push(orig[i].clone());
        i += 1;
    }
    while toks.len() > 1 {
        let last_norm = norm_word_of(toks.last().unwrap());
        if matches!(last_norm.as_str(), "в" | "на" | "с" | "со" | "по" | "и" | "а" | "о" | "об" | "у" | "к") {
            toks.pop();
        } else {
            break;
        }
    }
    toks.join(" ")
}

fn span_kind(orig: &[String], phrase_start: usize, phrase: &str) -> (NodeKind, bool) {
    let proper = phrase
        .split_whitespace()
        .next()
        .and_then(|w| w.chars().next())
        .map(|c| c.is_uppercase())
        .unwrap_or(false)
        && phrase_start > 0;
    if proper {
        (NodeKind::Entity, true)
    } else {
        let _ = orig;
        (NodeKind::Concept, false)
    }
}

fn resolve_subject_phrase(
    orig: &[String],
    norm: &[String],
    end: usize,
    max: usize,
    title: &str,
    heading: &str,
) -> (String, NodeKind, bool, f32) {
    let fallback_title = if title_subject_allowed(title, heading) {
        title.to_string()
    } else {
        String::new()
    };
    let span = clean_left(orig, norm, end, max);
    if span.is_empty() {
        return (fallback_title, NodeKind::Entity, true, 0.75);
    }
    let first_norm = norm_word_of(span.split_whitespace().next().unwrap_or(""));
    if is_pronoun_word(&first_norm) && span.split_whitespace().count() <= 2 {
        return (fallback_title, NodeKind::Entity, true, 0.75);
    }
    if norm_phrase(&span) == norm_phrase(title) {
        return (title.to_string(), NodeKind::Entity, true, 0.9);
    }
    let start = end.saturating_sub(max);
    let (kind, proper) = span_kind(orig, start, &span);
    (span, kind, proper, if proper { 0.5 } else { 0.7 })
}

fn negated_before(norm: &[String], pos: usize) -> bool {
    pos > 0 && norm[pos - 1] == "не"
}

fn title_subject_allowed(article_title: &str, heading: &str) -> bool {
    heading.trim().is_empty() || norm_phrase(heading) == norm_phrase(article_title)
}

pub fn extract_triplets(sentence: &str, article_title: &str, heading: &str) -> Vec<TripletCandidate> {
    let orig = wiki_original_tokens(sentence);
    let norm = wiki_norm_tokens(&orig);
    if !(4..=40).contains(&orig.len()) {
        return Vec::new();
    }
    if sentence.trim_start().starts_with(['*', '-', '#']) {
        return Vec::new();
    }
    let mut out: Vec<TripletCandidate> = Vec::new();
    let mk = |subject: String,
              subject_kind: NodeKind,
              subject_proper: bool,
              relation: RelationType,
              object: String,
              object_kind: NodeKind,
              object_proper: bool,
              weight: f32,
              negated: bool,
              rule: RuleId|
     -> TripletCandidate {
        TripletCandidate {
            subject,
            subject_kind,
            subject_proper,
            relation,
            object,
            object_kind,
            object_proper,
            weight: weight.clamp(0.05, 1.0),
            negated,
            rule,
            attrs: BTreeMap::new(),
        }
    };

    // PartOf через «является частью» — раньше определения.
    if let Some(pos) = find_subseq(&norm, &["является", "частью"]) {
        let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, pos, 5, article_title, heading);
        let o = clean_right(&orig, &norm, pos + 2, 6);
        if !s.is_empty() && !o.is_empty() {
            let (ok, op) = span_kind(&orig, pos + 2, &o);
            out.push(mk(s, sk, sp, RelationType::PartOf, o, ok, op, 0.7, false, RuleId::PredicateLexicon));
            return out;
        }
    }

    // Определение.
    let is_dash_def = sentence.contains("— это") || sentence.contains("– это");
    let mut def_pos: Option<(usize, usize, bool)> = None; // (pos, len, is_alias)
    for (pat, alias) in [
        (&["представляет", "собой"][..], false),
        (&["называется"][..], true),
        (&["является"][..], false),
    ] {
        if let Some(pos) = find_subseq(&norm, pat) {
            def_pos = Some((pos, pat.len(), alias));
            break;
        }
    }
    if def_pos.is_none() && is_dash_def {
        if let Some(pos) = find_subseq(&norm, &["это"]) {
            def_pos = Some((pos, 1, false));
        }
    }
    if let Some((pos, len, is_alias)) = def_pos {
        let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, pos, 5, article_title, heading);
        let o = clean_right(&orig, &norm, pos + len, 6);
        if !o.is_empty() && !s.is_empty() {
            if is_alias {
                // не ребро: объект — алиас титульного узла; в кандидаты не кладём.
            } else {
                let (ok, op) = span_kind(&orig, pos + len, &o);
                let neg = negated_before(&norm, pos);
                out.push(mk(
                    s,
                    sk,
                    sp,
                    RelationType::IsA,
                    o,
                    ok,
                    op,
                    if neg { 0.68 } else { 0.85 },
                    neg,
                    RuleId::WikiDefinition,
                ));
                return out;
            }
        }
    }

    // Создатель: пассив раньше актива (стем «придум» ловит оба).
    const PASSIVE: &[&str] = &["создан", "создана", "придуман", "основан", "разработан", "изобретен"];
    const ACTIVE_STEMS: &[&str] = &["создал", "создала", "создали", "придум", "изобрет", "основал", "основала", "разработал", "разработала", "сконструировал"];
    let mut handled_creator = false;
    for (i, tok) in norm.iter().enumerate() {
        if PASSIVE.iter().any(|p| tok.starts_with(p)) {
            let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 5, article_title, heading);
            let o = clean_right(&orig, &norm, i + 1, 4);
            if !o.is_empty() && !s.is_empty() {
                out.push(mk(s, sk, sp, RelationType::CreatedBy, o, NodeKind::Person, true, 0.7, negated_before(&norm, i), RuleId::PredicateLexicon));
                handled_creator = true;
            }
            break;
        }
    }
    if !handled_creator {
        for (i, tok) in norm.iter().enumerate() {
            if ACTIVE_STEMS.iter().any(|st| tok.starts_with(st)) {
                let (creator, ck, cp, _cw) = resolve_subject_phrase(&orig, &norm, i, 4, article_title, heading);
                let thing = clean_right(&orig, &norm, i + 1, 4);
                if !thing.is_empty() && !creator.is_empty() {
                    out.push(mk(thing, NodeKind::Entity, true, RelationType::CreatedBy, creator, ck, cp, 0.7, negated_before(&norm, i), RuleId::PredicateLexicon));
                }
                break;
            }
        }
    }

    // Причинность.
    for pat in [&["потому", "что"][..], &["из-за"][..], &["вследствие"][..]] {
        if let Some(pos) = find_subseq(&norm, pat) {
            let cause = clean_right(&orig, &norm, pos + pat.len(), 6);
            let (effect, ek, ep, _cw) = if pos == 0 {
                (
                    if title_subject_allowed(article_title, heading) {
                        article_title.to_string()
                    } else {
                        String::new()
                    },
                    NodeKind::Entity,
                    true,
                    0.75,
                )
            } else {
                resolve_subject_phrase(&orig, &norm, pos, 6, article_title, heading)
            };
            if !cause.is_empty() && !effect.is_empty() {
                let (ck, cp) = span_kind(&orig, pos + pat.len(), &cause);
                out.push(mk(effect, ek, ep, RelationType::CausedBy, cause, ck, cp, 0.65, false, RuleId::PredicateLexicon));
            }
            break;
        }
    }

    // Пугает / боится.
    for (i, tok) in norm.iter().enumerate() {
        if tok.starts_with("пуга") && tok != "пугает" || tok == "пугает" || tok == "пугают" {
            let (stim, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 4, article_title, heading);
            let victim = clean_right(&orig, &norm, i + 1, 4);
            if !victim.is_empty() && !stim.is_empty() {
                let (ok, op) = span_kind(&orig, i + 1, &victim);
                out.push(mk(stim, sk, sp, RelationType::Startles, victim, ok, op, 0.65, negated_before(&norm, i), RuleId::PredicateLexicon));
            }
            break;
        }
    }
    for (i, tok) in norm.iter().enumerate() {
        if tok.starts_with("бои") {
            let (feared_by, fk, fp, _cw) = resolve_subject_phrase(&orig, &norm, i, 4, article_title, heading);
            let stim = clean_right(&orig, &norm, i + 1, 4);
            if !stim.is_empty() && !feared_by.is_empty() {
                let (sk, sp) = span_kind(&orig, i + 1, &stim);
                out.push(mk(stim, sk, sp, RelationType::Startles, feared_by, fk, fp, 0.65, negated_before(&norm, i), RuleId::PredicateLexicon));
            }
            break;
        }
    }

    // Таблица предикатов (многословные раньше однословных обрабатываются порядком цикла).
    struct PredRule {
        pat: &'static [&'static str],
        rel: RelationType,
        conf: f32,
    }
    let rules: &[PredRule] = &[
        PredRule { pat: &["состоит", "из"], rel: RelationType::HasPart, conf: 0.7 },
        PredRule { pat: &["включает", "в", "себя"], rel: RelationType::HasPart, conf: 0.7 },
        PredRule { pat: &["входит", "в", "состав"], rel: RelationType::PartOf, conf: 0.7 },
        PredRule { pat: &["относится", "к"], rel: RelationType::IsA, conf: 0.7 },
        PredRule { pat: &["принадлежит", "к"], rel: RelationType::IsA, conf: 0.7 },
        PredRule { pat: &["используется", "для"], rel: RelationType::UsedFor, conf: 0.7 },
        PredRule { pat: &["применяется", "для"], rel: RelationType::UsedFor, conf: 0.7 },
        PredRule { pat: &["приводит", "к"], rel: RelationType::Causes, conf: 0.7 },
    ];
    for rule in rules {
        if let Some(pos) = find_subseq(&norm, rule.pat) {
            let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, pos, 5, article_title, heading);
            let obj_full_start = pos + rule.pat.len();
            // HasPart: список через «и» — до 3 рёбер.
            if rule.rel == RelationType::HasPart {
                let rest_norm = &norm[obj_full_start..];
                let mut parts: Vec<(usize, usize)> = Vec::new();
                let mut start_rel = 0usize;
                for (j, t) in rest_norm.iter().enumerate() {
                    if t == "и" {
                        parts.push((start_rel, j));
                        start_rel = j + 1;
                    }
                }
                parts.push((start_rel, rest_norm.len()));
                let mut made = 0;
                for (a, b) in parts {
                    if made >= 3 {
                        break;
                    }
                    let phrase: Vec<&String> = orig[obj_full_start + a..obj_full_start + b].iter().collect();
                    let phrase_norm: Vec<&String> = norm[obj_full_start + a..obj_full_start + b].iter().collect();
                    if phrase_norm.is_empty() {
                        continue;
                    }
                    let obj_label = phrase
                        .iter()
                        .skip_while(|w| {
                            let n = norm_word_of(w);
                            is_detail_stop_word(&n) || matches!(n.as_str(), "в" | "на" | "с")
                        })
                        .take(4)
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    if obj_label.is_empty() || s.is_empty() {
                        continue;
                    }
                    out.push(mk(s.clone(), sk, sp, rule.rel, obj_label, NodeKind::Concept, false, rule.conf, negated_before(&norm, pos), RuleId::PredicateLexicon));
                    made += 1;
                }
            } else {
                let o = clean_right(&orig, &norm, obj_full_start, 6);
                if !o.is_empty() && !s.is_empty() {
                    let (ok, op) = span_kind(&orig, obj_full_start, &o);
                    out.push(mk(s, sk, sp, rule.rel, o, ok, op, rule.conf, negated_before(&norm, pos), RuleId::PredicateLexicon));
                }
            }
            break;
        }
    }

    // находится/расположен в
    for (i, tok) in norm.iter().enumerate() {
        if tok == "находится" || tok.starts_with("располож") {
            if let Some(prep) = norm.get(i + 1) {
                if prep == "в" || prep == "на" {
                    let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 5, article_title, heading);
                    let o = clean_right(&orig, &norm, i + 2, 5);
                    if !o.is_empty() && !s.is_empty() {
                        let (ok, op) = span_kind(&orig, i + 2, &o);
                        out.push(mk(s, sk, sp, RelationType::LocatedIn, o, ok, op, 0.7, negated_before(&norm, i), RuleId::PredicateLexicon));
                    }
                    break;
                }
            }
        }
    }

    // питается / ест
    for (i, tok) in norm.iter().enumerate() {
        if tok == "питается" || tok == "питаются" || tok == "ест" || tok == "едят" {
            let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 5, article_title, heading);
            let o = clean_right(&orig, &norm, i + 1, 5);
            if !o.is_empty() && !s.is_empty() {
                let (ok, op) = span_kind(&orig, i + 1, &o);
                out.push(mk(s, sk, sp, RelationType::Eats, o, ok, op, 0.7, negated_before(&norm, i), RuleId::PredicateLexicon));
            }
            break;
        }
    }

    // вызывает
    for (i, tok) in norm.iter().enumerate() {
        if tok == "вызывает" || tok == "вызывают" {
            let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 5, article_title, heading);
            let o = clean_right(&orig, &norm, i + 1, 5);
            if !o.is_empty() && !s.is_empty() {
                let (ok, op) = span_kind(&orig, i + 1, &o);
                out.push(mk(s, sk, sp, RelationType::Causes, o, ok, op, 0.7, negated_before(&norm, i), RuleId::PredicateLexicon));
            }
            break;
        }
    }

    // Числа + единицы.
    const UNITS: &[&str] = &[
        "см", "мм", "м", "км", "кг", "г", "л", "мл", "°c", "градусов", "градуса", "лет", "года",
        "год", "км/ч", "метров", "сантиметров",
    ];
    for i in 0..norm.len() {
        let Ok(value) = norm[i].replace(',', ".").parse::<f64>() else {
            continue;
        };
        let Some(unit_raw) = orig.get(i + 1) else {
            continue;
        };
        let unit_norm = norm.get(i + 1).cloned().unwrap_or_default();
        if !UNITS.contains(&unit_norm.as_str()) && unit_norm.chars().count() > 4 {
            continue;
        }
        let (s, sk, sp, _cw) = resolve_subject_phrase(&orig, &norm, i, 5, article_title, heading);
        if s.is_empty() {
            continue;
        }
        let mut cand = mk(
            s,
            sk,
            sp,
            RelationType::HasProperty,
            format!("{} {}", value, unit_norm),
            NodeKind::Value,
            false,
            0.6,
            false,
            RuleId::WikiNumberValue,
        );
        set_attr(&mut cand.attrs, "numeric_value", JsonValue::from(value));
        set_attr(&mut cand.attrs, "unit", JsonValue::String(unit_raw.clone()));
        out.push(cand);
        break;
    }

    out.sort_by(|a, b| {
        b.weight
            .partial_cmp(&a.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.subject.cmp(&b.subject))
            .then_with(|| a.object.cmp(&b.object))
    });
    out.truncate(MAX_TRIPLETS_PER_SENTENCE);
    out
}
