use std::collections::HashSet;
use std::sync::Mutex;

use whyed_code::models::knowledge::graph::extract_triplets;
use whyed_code::models::knowledge::{NodeKind, Provenance, RelationType};
use whyed_code::models::memory::UserMemory;
use whyed_code::models::personality::{EmotionDominant, PersonalityEngine};
use whyed_code::models::small::SmallModel;
use whyed_code::models::wikipedia::text::wiki_url;
use whyed_code::models::wikipedia::{
    article_from_pages, save_article_cache, ExtractPage, WikiArticle, WikiSection,
};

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

fn extract_page(title: &str, index: u32, extract: &str) -> ExtractPage {
    ExtractPage {
        title: Some(title.to_string()),
        index: Some(index),
        extract: Some(extract.to_string()),
        fullurl: None,
        missing: None,
    }
}

fn long_text(prefix: &str) -> String {
    let sentence = format!("{} — это длинное описание с разными словами и фактами для проверки выбора статьи. ", prefix);
    sentence.repeat(4)
}

fn any_marker(answer: &str, pool: &[String]) -> Option<String> {
    pool.iter().find(|marker| answer.contains(marker.as_str())).cloned()
}

fn any_pool_marker(answer: &str, engine: &PersonalityEngine) -> Option<String> {
    let profile = engine.profile();
    for pool in [
        &profile.sadness,
        &profile.fear,
        &profile.joy,
        &profile.anger,
        &profile.misunderstanding,
    ] {
        if let Some(found) = any_marker(answer, pool) {
            return Some(found);
        }
    }
    None
}

// ---- Б4: выбор статьи ----

#[test]
fn exact_short_title_beats_long_unrelated() {
    let pages = vec![
        extract_page(
            "Останкинская телебашня",
            1,
            &long_text("Останкинская телебашня"),
        ),
        extract_page("Эйфелева башня", 2, "Эйфелева башня — башня в Париже."),
    ];
    let article = article_from_pages(&pages, "эйфелева башня").unwrap();
    assert_eq!(article.title, "Эйфелева башня");
}

#[test]
fn only_disambiguation_returns_none() {
    let pages = vec![extract_page(
        "Кошка (значения)",
        1,
        "Кошка:\n\nКошка — животное.\n\nСм. также\n\nКошка (фильм)",
    )];
    assert!(article_from_pages(&pages, "кошка").is_none());
    let pages = vec![extract_page(
        "Меркурий (значения)",
        1,
        "Меркурий:\n\nМеркурий — планета.\n\nСм. также\n\nМеркурий (элемент)",
    )];
    assert!(article_from_pages(&pages, "меркурий").is_none());
}

#[test]
fn partial_overlap_multi_token_beats_first() {
    let pages = vec![
        extract_page("Кошка", 1, &long_text("Кошка")),
        extract_page("Домашняя кошка", 2, &long_text("Домашняя кошка")),
    ];
    let article = article_from_pages(&pages, "домашняя кошка").unwrap();
    assert_eq!(article.title, "Домашняя кошка");
}

#[test]
fn wiki_url_regression() {
    assert_eq!(
        wiki_url("Эйфелева башня"),
        "https://ru.wikipedia.org/wiki/%D0%AD%D0%B9%D1%84%D0%B5%D0%BB%D0%B5%D0%B2%D0%B0_%D0%B1%D0%B0%D1%88%D0%BD%D1%8F"
    );
    assert_eq!(
        wiki_url("100% гарантия?"),
        "https://ru.wikipedia.org/wiki/100%25_%D0%B3%D0%B0%D1%80%D0%B0%D0%BD%D1%82%D0%B8%D1%8F%3F"
    );
}

// ---- Б3: ambivalent-память ----

#[test]
fn ambivalent_same_message() {
    let mut mem = UserMemory::default();
    mem.learn_from("я люблю чай и ненавижу чай");
    assert!(mem.likes.is_empty(), "likes: {:?}", mem.likes);
    assert!(mem.dislikes.is_empty(), "dislikes: {:?}", mem.dislikes);
    assert!(
        mem.facts.iter().any(|f| f.contains("любит и не любит чай")),
        "facts: {:?}",
        mem.facts
    );
}

#[test]
fn ambivalent_cross_turn_no_fact_dup() {
    let mut mem = UserMemory::default();
    mem.learn_from("я люблю чай");
    assert_eq!(mem.likes, vec!["чай".to_string()]);
    mem.learn_from("я ненавижу чай");
    assert!(mem.likes.is_empty(), "likes: {:?}", mem.likes);
    assert!(mem.dislikes.is_empty(), "dislikes: {:?}", mem.dislikes);
    let count = mem
        .facts
        .iter()
        .filter(|f| f.contains("любит и не любит чай"))
        .count();
    assert_eq!(count, 1, "facts: {:?}", mem.facts);
    mem.learn_from("я люблю чай и ненавижу чай");
    let count = mem
        .facts
        .iter()
        .filter(|f| f.contains("любит и не любит чай"))
        .count();
    assert_eq!(count, 1, "facts after repeat: {:?}", mem.facts);
}

#[test]
fn ambivalent_message_report() {
    let mut model = fresh_model();
    let answer = model.reply("я люблю чай, но ненавижу чай");
    assert!(
        answer.contains("любит и не любит чай"),
        "unexpected answer: {answer}"
    );
    let report = model.memory_report();
    assert!(
        report.contains("любит и не любит чай"),
        "unexpected report: {report}"
    );
    assert!(
        !report.contains("Нравится: чай"),
        "unexpected report: {report}"
    );
}

// ---- Б1: гейт Why ----

#[test]
fn why_below_gate_honest_refusal() {
    let mut model = fresh_model();
    seed(&mut model, "огурец", RelationType::Startles, "кошка", 0.55);
    let answer = model.reply("почему кошка боится огурца?");
    assert!(
        answer.contains("не знаю точной причины"),
        "unexpected answer: {answer}"
    );
    assert!(answer.contains("кошк"), "unexpected answer: {answer}");
    assert!(!answer.contains("пугает кошку"), "unexpected: {answer}");
    assert!(!answer.contains("Судя по статье"), "unexpected: {answer}");
    assert!(!answer.contains("боится огурца"), "unexpected: {answer}");
}

#[test]
fn why_without_edge_honest_refusal() {
    let answer = fresh_model().reply("почему кошка боится огурца?");
    assert!(
        answer.contains("не знаю точной причины"),
        "unexpected answer: {answer}"
    );
    assert!(!answer.contains("пугает кошку"), "unexpected: {answer}");
}

#[test]
fn why_above_gate_still_answers() {
    let mut model = fresh_model();
    seed(&mut model, "огурец", RelationType::Startles, "кошка", 0.9);
    seed(&mut model, "огурец", RelationType::Causes, "стресс", 0.9);
    let answer = model.reply("почему кошка боится огурца?");
    assert!(answer.contains("кошк"), "unexpected answer: {answer}");
    assert!(
        answer.to_lowercase().contains("огурец"),
        "unexpected answer: {answer}"
    );
    assert!(
        !answer.contains("не знаю точной причины"),
        "unexpected answer: {answer}"
    );
}

#[test]
fn assert_at_055_still_answers_with_hedge() {
    let mut model = fresh_model();
    model.knowledge_graph_mut().add_triplet(
        "Аня",
        RelationType::GreaterThan,
        "Борис",
        NodeKind::Entity,
        NodeKind::Entity,
        0.55,
        Provenance::Wiki {
            title: "Сравнение".to_string(),
            url: "https://ru.wikipedia.org/wiki/Сравнение".to_string(),
        },
        None,
    );
    let answer = model.reply("кто больше: Аня или Борис?");
    assert!(answer.contains("больше"), "unexpected answer: {answer}");
    assert!(answer.contains("Судя по статье"), "unexpected answer: {answer}");
}

#[test]
fn pronoun_subject_outside_intro_skipped() {
    let intro = extract_triplets("Он пугает кошку ночью.", "Собака", "");
    assert!(
        intro
            .iter()
            .any(|t| t.relation == RelationType::Startles && t.subject == "Собака"),
        "intro pronoun candidate missing"
    );
    let section = extract_triplets("Он пугает кошку ночью.", "Собака", "Обитание");
    assert!(
        !section
            .iter()
            .any(|t| t.relation == RelationType::Startles && t.subject == "Собака"),
        "outside-intro pronoun candidate kept"
    );
}

#[test]
fn why_with_unresolved_entities_uses_legacy() {
    let answer = fresh_model().reply("почему?");
    assert!(
        !answer.contains("не знаю точной причины"),
        "unexpected answer: {answer}"
    );
}

// ---- Б2: стиль и контекст ----

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct CacheEnvGuard {
    previous: Option<String>,
    dir: std::path::PathBuf,
}

impl Drop for CacheEnvGuard {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var("WHYED_CACHE_DIR", value),
            None => std::env::remove_var("WHYED_CACHE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn disk_cache_followup_without_search_and_no_personality_marker() {
    let _lock = ENV_LOCK.lock().unwrap();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "whyed-soul-cache-{}-{}",
        std::process::id(),
        nanos
    ));
    let guard = CacheEnvGuard {
        previous: std::env::var("WHYED_CACHE_DIR").ok(),
        dir: dir.clone(),
    };
    let article = WikiArticle {
        title: "Кошка".to_string(),
        url: wiki_url("Кошка"),
        sections: vec![WikiSection {
            heading: String::new(),
            text: "Кошка — домашнее животное семейства кошачьих. Кошки мурлычут, когда им спокойно и хорошо."
                .to_string(),
        }],
    };
    for key in ["кошка", "кошку", "Кошка"] {
        save_article_cache(&dir, key, &article, false);
    }
    for key in ["кошка", "кошку", "Кошка"] {
        save_article_cache(&dir, key, &article, true);
    }
    std::env::set_var("WHYED_CACHE_DIR", &dir);

    let mut model = fresh_model();
    model.set_search_enabled(true);
    let answer = model.reply("расскажи про кошку подробно");
    assert!(answer.contains("Кошка"), "unexpected answer: {answer}");
    assert!(answer.contains("мурлычут"), "unexpected answer: {answer}");
    let engine = PersonalityEngine::new();
    assert!(
        any_pool_marker(&answer, &engine).is_none(),
        "wiki answer got personality marker: {answer}"
    );

    model.set_search_enabled(false);
    let followup = model.reply("а теперь академическим языком");
    assert!(followup.contains("мурлычут"), "unexpected: {followup}");
    assert!(!followup.contains("про что"), "topic lost: {followup}");

    drop(guard);
}

#[test]
fn sre_topic_followup_honest_without_cache() {
    let mut model = fresh_model();
    seed(&mut model, "огурчик", RelationType::Startles, "шнобель", 0.9);
    let answer = model.reply("почему шнобель боится огурчика?");
    assert!(answer.contains("шнобель"), "unexpected answer: {answer}");
    let followup = model.reply("а теперь академическим языком");
    assert!(
        followup.contains("Тема «шнобель»"),
        "unexpected followup: {followup}"
    );
    assert!(
        followup.contains("без сохранённой статьи"),
        "unexpected followup: {followup}"
    );
}

#[test]
fn last_sre_topic_cleared_on_forget_all() {
    let mut model = fresh_model();
    seed(&mut model, "огурчик", RelationType::Startles, "шнобель", 0.9);
    model.reply("почему шнобель боится огурчика?");
    model.forget_all();
    let followup = model.reply("а теперь академическим языком");
    assert!(
        !followup.contains("Тема «шнобель»"),
        "stale SRE topic survived forget: {followup}"
    );
}

#[test]
fn followup_without_any_topic_asks_clarifying_question() {
    let answer = fresh_model().reply("а теперь академическим языком");
    let asked = ["про что", "о чём именно", "выбрали тему", "про что именно"]
        .iter()
        .any(|needle| answer.contains(needle));
    assert!(asked, "unexpected answer: {answer}");
}

// ---- Личность ----

#[test]
fn personality_detect_negation_and_tie() {
    let engine = PersonalityEngine::new();
    assert_eq!(engine.detect("не грустно"), EmotionDominant::Neutral);
    assert_eq!(
        engine.detect("мне грустно и радостно"),
        EmotionDominant::Neutral
    );
}

#[test]
fn personality_detect_dominant() {
    let engine = PersonalityEngine::new();
    assert_eq!(
        engine.detect("мне очень грустно и тоскливо"),
        EmotionDominant::Sadness
    );
    assert_eq!(
        engine.detect("мне страшно и тревожно"),
        EmotionDominant::Fear
    );
}

#[test]
fn sad_intent_has_no_marker_duplicate() {
    let engine = PersonalityEngine::new();
    let answer = fresh_model().reply("мне грустно");
    let template_hit = [
        "Мне жаль это слышать",
        "Сделай глубокий вдох",
        "Плохие дни проходят",
        "мне правда жаль",
    ]
    .iter()
    .any(|needle| answer.contains(needle));
    assert!(template_hit, "unexpected answer: {answer}");
    assert!(
        any_marker(&answer, &engine.profile().sadness).is_none(),
        "duplicate marker on sad intent: {answer}"
    );
}

#[test]
fn chat_marker_cooldown_and_anti_repeat() {
    let engine = PersonalityEngine::new();
    let pool = engine.profile().sadness.clone();
    let mut model = fresh_model();
    let a1 = model.reply("мне грустно, расскажи шутку");
    let m1 = any_marker(&a1, &pool).expect("first sad joke answer should carry a marker");
    let a2 = model.reply("мне грустно, расскажи шутку");
    assert!(
        any_marker(&a2, &pool).is_none(),
        "cooldown violated: {a2}"
    );
    let a3 = model.reply("расскажи шутку");
    assert!(any_marker(&a3, &pool).is_none(), "neutral got marker: {a3}");
    let a4 = model.reply("мне грустно, расскажи шутку");
    let m4 = any_marker(&a4, &pool).expect("marker should return after cooldown");
    assert_ne!(m1, m4, "anti-repeat violated");
}

#[test]
fn sre_marker_prefix_only_for_fear_not_joy() {
    let engine = PersonalityEngine::new();
    let fear_pool = engine.profile().fear.clone();
    let joy_pool = engine.profile().joy.clone();

    let mut fear_model = fresh_model();
    seed(&mut fear_model, "огурец", RelationType::Startles, "кошка", 0.9);
    let fear_answer = fear_model.reply("почему кошка боится огурца мне страшно");
    assert!(
        any_marker(&fear_answer, &fear_pool).is_some(),
        "fear marker missing: {fear_answer}"
    );
    assert!(fear_answer.contains("кошк"), "unexpected: {fear_answer}");

    let mut joy_model = fresh_model();
    seed(&mut joy_model, "огурец", RelationType::Startles, "кошка", 0.9);
    let joy_answer = joy_model.reply("почему кошка боится огурца мне весело");
    assert!(
        any_marker(&joy_answer, &joy_pool).is_none(),
        "joy marker leaked into SRE: {joy_answer}"
    );
    assert!(joy_answer.contains("кошк"), "unexpected: {joy_answer}");
}

#[test]
fn calculator_and_memory_no_marker() {
    let engine = PersonalityEngine::new();
    let mut model = fresh_model();
    let calc = model.reply("2+2");
    assert!(calc.contains('4'), "unexpected answer: {calc}");
    assert!(
        any_pool_marker(&calc, &engine).is_none(),
        "calculator got marker: {calc}"
    );
    let memory = model.reply("меня зовут Аня");
    assert!(
        any_pool_marker(&memory, &engine).is_none(),
        "memory ack got marker: {memory}"
    );
}

#[test]
fn graph_nodes_seen_set_sanity() {
    let seen: HashSet<u64> = HashSet::from([1, 2, 3]);
    assert_eq!(seen.len(), 3);
}
