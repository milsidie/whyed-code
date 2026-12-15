use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use whyed_code::models::learning::{scrub_candidate, LearnedStore};
use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;

fn model() -> SmallModel {
    let mut model = SmallModel::trained_with_memory(UserMemory::default());
    model.set_search_enabled(false);
    model
}

fn temp_learned_path(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "whyed-learning-test-{}-{}-{}.json",
        std::process::id(),
        tag,
        nanos
    ))
}

#[test]
fn rate_good_learns_and_reset_forgets() {
    let mut model = model();
    model.reply("салют");
    let answer = model.rate_last(true);
    assert!(answer.contains("Запомнила"), "unexpected answer: {answer}");
    let report = model.learning_report();
    assert!(report.contains("greeting"), "unexpected report: {report}");
    let removed = model.reset_learning();
    assert_eq!(removed, 1);
    assert!(model.learning_report().contains("пока нет"));
}

#[test]
fn rate_bad_does_not_learn() {
    let mut model = model();
    model.reply("салют");
    let answer = model.rate_last(false);
    assert!(answer.contains("Поняла"), "unexpected answer: {answer}");
    assert!(model.learning_report().contains("пока нет"));
}

#[test]
fn rate_without_turn_asks_for_text() {
    let mut model = model();
    let answer = model.rate_last(true);
    assert!(answer.contains("Сначала напишите"), "unexpected answer: {answer}");
}

#[test]
fn scrub_rejects_personal_data() {
    let mut memory = UserMemory::default();
    memory.name = Some("Аня".to_string());
    assert_eq!(scrub_candidate("меня зовут Аня", &memory), None);
    assert_eq!(scrub_candidate("мой телефон 89161234567", &memory), None);
    assert_eq!(scrub_candidate("напиши мне на почту a@b.example", &memory), None);
    assert_eq!(scrub_candidate("мой день рождения 5 мая 1990", &memory), None);
    assert_eq!(
        scrub_candidate("расскажи шутку", &memory).as_deref(),
        Some("расскажи шутку")
    );
}

#[test]
fn learned_example_from_file_classifies() {
    let path = temp_learned_path("load");
    let mut store = LearnedStore::load_from(path.clone());
    assert!(store.add("greeting", "доброго времени суток дружище", "test"));
    let store = LearnedStore::load_from(path.clone());
    assert_eq!(store.examples.len(), 1);
    let mut model = SmallModel::trained_with_memory_and_learned(
        UserMemory::default(),
        store,
    );
    model.set_search_enabled(false);
    let answer = model.reply("доброго времени суток, дружище!");
    let markers = ["Привет", "привет", "Здравствуйте", "Хей", "Рада"];
    assert!(
        markers.iter().any(|marker| answer.contains(marker)),
        "unexpected answer: {answer}"
    );
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{}.bak", path.display()));
    let feedback = path
        .parent()
        .map(|parent| parent.join(".whyed_feedback.jsonl"));
    if let Some(feedback) = feedback {
        let _ = std::fs::remove_file(feedback);
    }
}

#[test]
fn session_restores_turns_and_last_intent() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "whyed-session-test-{}-{}",
        std::process::id(),
        nanos
    ));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("learned.json");
    let mut first = SmallModel::trained_with_memory_and_learned(
        UserMemory::default(),
        LearnedStore::load_from(path.clone()),
    );
    first.set_search_enabled(false);
    first.reply("привет");
    first.reply("расскажи шутку");
    let mut second = SmallModel::trained_with_memory_and_learned(
        UserMemory::default(),
        LearnedStore::load_from(path.clone()),
    );
    second.set_search_enabled(false);
    let joke_answer = second.reply("ещё");
    let markers = ["Программист", "Хэллоуин", "магазин", "детектив", "кофе в код", "Два байта"];
    assert!(
        markers.iter().any(|marker| joke_answer.contains(marker)),
        "unexpected answer: {joke_answer}"
    );
    let turns_answer = second.reply("сколько сообщений?");
    assert!(turns_answer.contains("4 сообщения"), "unexpected answer: {turns_answer}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn forget_all_clears_learning() {
    let path = temp_learned_path("forget");
    let mut store = LearnedStore::load_from(path.clone());
    assert!(store.add("greeting", "доброго времени суток дружище", "test"));
    let mut model = SmallModel::trained_with_memory_and_learned(
        UserMemory::default(),
        store,
    );
    model.set_search_enabled(false);
    assert!(!model.learning_report().contains("пока нет"));
    model.forget_all();
    assert!(model.learning_report().contains("пока нет"));
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{}.bak", path.display()));
}
