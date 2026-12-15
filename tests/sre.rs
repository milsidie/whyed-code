use std::collections::{HashMap, HashSet};

use whyed_code::models::knowledge::graph::extract_triplets;
use whyed_code::models::knowledge::nlg::{synthesize, NlgState, SpeechAct, SreQuery};
use whyed_code::models::knowledge::{
    KnowledgeGraph, NodeKind, Provenance, RelationType, ResolveCtx,
};
use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;
use whyed_code::models::wikipedia::WikiStyle;

fn fresh_model() -> SmallModel {
    let mut model = SmallModel::trained_with_memory(UserMemory::default());
    model.set_search_enabled(false);
    model
}

fn entity(label: &str) -> NodeKind {
    if label.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) && label.chars().count() > 2 {
        NodeKind::Entity
    } else {
        NodeKind::Concept
    }
}

fn seed(model: &mut SmallModel, subject: &str, relation: RelationType, object: &str, weight: f32) {
    model.knowledge_graph_mut().add_triplet(
        subject,
        relation,
        object,
        entity(subject),
        entity(object),
        weight,
        Provenance::Hardcoded,
        None,
    );
}

#[test]
fn transitive_chain_a_gt_b_gt_c() {
    let mut model = fresh_model();
    seed(&mut model, "Аня", RelationType::GreaterThan, "Борис", 0.9);
    seed(&mut model, "Борис", RelationType::GreaterThan, "Вера", 0.9);
    let answer = model.reply("кто больше: Аня или Вера?");
    assert!(answer.contains("Аня"), "unexpected answer: {answer}");
    assert!(answer.contains("Вера"), "unexpected answer: {answer}");
    assert!(answer.contains("больше"), "unexpected answer: {answer}");
    assert!(!answer.contains("Вера больше"), "unexpected answer: {answer}");
}

#[test]
fn why_with_startles_edge() {
    let mut model = fresh_model();
    seed(&mut model, "огурец", RelationType::Startles, "кошка", 0.9);
    seed(&mut model, "огурец", RelationType::Causes, "стресс", 0.9);
    let answer = model.reply("почему кошка боится огурца?");
    assert!(answer.contains("кошк"), "unexpected answer: {answer}");
    assert!(
        answer.to_lowercase().contains("огурец"),
        "unexpected answer: {answer}"
    );
}

#[test]
fn cat_cucumber_without_edge_does_not_assert() {
    let answer = fresh_model().reply("почему кошка боится огурца?");
    assert!(
        !answer.contains("пугает кошку"),
        "hallucinated answer: {answer}"
    );
    assert!(
        !answer.contains("боится огурца"),
        "hallucinated answer: {answer}"
    );
}

#[test]
fn contradiction_likes_dislikes_clarifies() {
    let mut kg = KnowledgeGraph::in_memory();
    let mut weed = UserMemory::default();
    weed.likes = vec!["чай".to_string()];
    weed.dislikes = vec!["чай".to_string()];
    kg.from_memory(&weed);
    let user = kg.user_node().unwrap();
    let tea = kg
        .resolve_id(
            "чай",
            &ResolveCtx {
                kind: Some(NodeKind::Concept),
                owner: Some(user),
                proper: false,
            },
        )
        .unwrap();
    let query = SreQuery {
        act: SpeechAct::Assert,
        subject: user,
        object: Some(tea),
        relation_hint: None,
        style: WikiStyle::Neutral,
        recent_assistant: Vec::new(),
        last_topic: None,
        is_followup: false,
        resolve_steps: Vec::new(),
    };
    let mut state = NlgState::from_seed(42);
    let generated = synthesize(&kg, &query, &mut state, 0).expect("clarify expected");
    assert!(
        generated.content.contains("уточни"),
        "unexpected: {}",
        generated.content
    );
}

#[test]
fn explain_after_sre_reply() {
    let mut model = fresh_model();
    seed(&mut model, "огурец", RelationType::Startles, "кошка", 0.9);
    model.reply("почему кошка боится огурца?");
    let explanation = model.explain_last();
    assert!(explanation.contains("кошк"), "unexpected: {explanation}");
    assert!(explanation.contains("0."), "unexpected: {explanation}");
    assert!(
        fresh_model().explain_last().contains("нечего объяснять"),
        "unexpected: {}",
        fresh_model().explain_last()
    );
}

#[test]
fn prune_ttl_respects_protection_and_hardcoded() {
    let mut kg = KnowledgeGraph::in_memory();
    let expired = kg
        .add_triplet(
            "альфа",
            RelationType::IsA,
            "бета",
            NodeKind::Concept,
            NodeKind::Concept,
            0.9,
            Provenance::Inferred {
                rule: "test".into(),
            },
            Some(10),
        )
        .unwrap();
    let protected = kg
        .add_triplet(
            "гамма",
            RelationType::IsA,
            "дельта",
            NodeKind::Concept,
            NodeKind::Concept,
            0.9,
            Provenance::Inferred {
                rule: "test".into(),
            },
            Some(10),
        )
        .unwrap();
    let hardcoded = kg
        .add_triplet(
            "омега",
            RelationType::IsA,
            "сигма",
            NodeKind::Concept,
            NodeKind::Concept,
            0.9,
            Provenance::Hardcoded,
            Some(10),
        )
        .unwrap();
    let protected_edges: HashSet<u64> = HashSet::from([protected]);
    let removed = kg.prune_weak(1000, &HashSet::new(), &protected_edges);
    assert!(kg.get_edge(expired).is_none(), "expired soft edge kept");
    assert!(kg.get_edge(protected).is_some(), "protected edge pruned");
    assert!(kg.get_edge(hardcoded).is_some(), "hardcoded edge pruned");
    assert_eq!(removed, 1);
}

#[test]
fn sre_disabled_is_legacy() {
    let mut model = fresh_model();
    seed(&mut model, "Аня", RelationType::GreaterThan, "Борис", 0.9);
    seed(&mut model, "Борис", RelationType::GreaterThan, "Вера", 0.9);
    model.set_sre_enabled(false);
    let answer = model.reply("кто больше: Аня или Вера?");
    assert!(
        !answer.contains("Аня > Борис"),
        "unexpected answer: {answer}"
    );
    assert!(model.explain_last().contains("нечего объяснять"));
}

#[test]
fn forget_rebuilds_user_subgraph_but_keeps_wiki() {
    let mut model = fresh_model();
    seed(&mut model, "Париж", RelationType::LocatedIn, "Франция", 0.9);
    model.reply("меня зовут Аня, я люблю чай");
    model.forget_all();
    let kg = model.knowledge_graph();
    let user = kg.user_node().expect("user node");
    let has_likes = kg
        .neighbors(user)
        .iter()
        .any(|(_, rel, _)| *rel == RelationType::Likes);
    assert!(!has_likes, "user likes survived forget");
    let paris = kg
        .resolve_id("Париж", &ResolveCtx::default())
        .expect("wiki node");
    assert!(
        kg.neighbors(paris)
            .iter()
            .any(|(_, rel, _)| *rel == RelationType::LocatedIn),
        "wiki edge lost on forget"
    );
}

#[test]
fn feedback_changes_trace_edge_weights() {
    let mut model = fresh_model();
    seed(&mut model, "огурец", RelationType::Startles, "кошка", 0.8);
    model.reply("почему кошка боится огурца?");
    let cat = model
        .knowledge_graph()
        .resolve_id("кошка", &ResolveCtx::default())
        .expect("cat node");
    let edge_id = model
        .knowledge_graph()
        .neighbors_in(cat)
        .into_iter()
        .find(|(_, rel, _)| *rel == RelationType::Startles)
        .map(|(eid, _, _)| eid)
        .expect("startles edge");
    let before = model.knowledge_graph().get_edge(edge_id).unwrap().weight;
    model.rate_last(true);
    let after_good = model.knowledge_graph().get_edge(edge_id).unwrap().weight;
    assert!(after_good > before, "good feedback did not raise weight");
    let learned_dialogue_edges = model
        .knowledge_graph()
        .all_edges()
        .iter()
        .filter(|e| matches!(&e.provenance, Provenance::Inferred { rule } if rule == "learned_dialogue"))
        .count();
    assert_eq!(learned_dialogue_edges, 0, "ADR-K2 violated");

    let mut model2 = fresh_model();
    seed(&mut model2, "огурец", RelationType::Startles, "кошка", 0.8);
    model2.reply("почему кошка боится огурца?");
    model2.rate_last(false);
    let after_bad = model2.knowledge_graph().get_edge(edge_id).unwrap().weight;
    assert!(after_bad < 0.7, "bad feedback did not lower weight: {after_bad}");
}

#[test]
fn same_as_cycle_canonical_terminates() {
    let mut kg = KnowledgeGraph::in_memory();
    kg.add_triplet(
        "А",
        RelationType::SameAs,
        "Б",
        NodeKind::Entity,
        NodeKind::Entity,
        0.9,
        Provenance::Hardcoded,
        None,
    );
    kg.add_triplet(
        "Б",
        RelationType::SameAs,
        "А",
        NodeKind::Entity,
        NodeKind::Entity,
        0.9,
        Provenance::Hardcoded,
        None,
    );
    let a = kg.resolve_id("А", &ResolveCtx::default()).unwrap();
    let b = kg.resolve_id("Б", &ResolveCtx::default()).unwrap();
    assert_eq!(kg.canonical(a), kg.canonical(b));
    let path = kg.find_path(a, b, &[RelationType::IsA], 4);
    assert!(path.is_some());
}

#[test]
fn extract_startles_and_definition_from_wiki_sentences() {
    let startles = extract_triplets("Огурец пугает кошку в доме.", "Кошка", "");
    assert!(
        startles
            .iter()
            .any(|t| t.relation == RelationType::Startles && t.subject.contains("гурец")),
        "no startles triplet: {:?}",
        startles.iter().map(|t| (&t.subject, &t.object)).collect::<Vec<_>>()
    );
    let definition = extract_triplets("Кошка — это домашнее животное.", "Кошка", "");
    assert!(
        definition
            .iter()
            .any(|t| t.relation == RelationType::IsA),
        "no definition triplet"
    );
    let feared = extract_triplets("Кошка очень сильно боится огурца.", "Кошка", "");
    assert!(
        feared
            .iter()
            .any(|t| t.relation == RelationType::Startles && t.subject.contains("гурц")),
        "feared-by inversion missing: {:?}",
        feared
            .iter()
            .map(|t| (t.relation, &t.subject, &t.object))
            .collect::<Vec<_>>()
    );
}

#[test]
fn find_path_uses_memo_and_detects_transitive() {
    let mut model = fresh_model();
    seed(&mut model, "Аня", RelationType::GreaterThan, "Борис", 0.9);
    seed(&mut model, "Борис", RelationType::GreaterThan, "Вера", 0.9);
    let kg = model.knowledge_graph();
    let anya = kg.resolve_id("Аня", &ResolveCtx::default()).unwrap();
    let vera = kg.resolve_id("Вера", &ResolveCtx::default()).unwrap();
    let mut memo: HashMap<u64, u64> = HashMap::new();
    let found = kg.find_path_memo(
        anya,
        vera,
        &[RelationType::GreaterThan],
        6,
        &mut memo,
    );
    assert!(found.is_some());
    assert!(!memo.is_empty());
}
