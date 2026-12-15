use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;

fn model() -> SmallModel {
    SmallModel::trained_with_memory(UserMemory::default())
}

#[test]
fn calculator_with_digits() {
    let answer = model().reply("посчитай 12*(3+4)");
    assert!(answer.contains("84"), "unexpected answer: {answer}");
}

#[test]
fn calculator_with_words() {
    let answer = model().reply("сколько будет пять плюс три");
    assert!(answer.contains("8"), "unexpected answer: {answer}");
}

#[test]
fn remembers_facts_in_session() {
    let mut model = model();
    model.reply("меня зовут Аня, мне 25 лет, я живу в Казани");
    assert!(model.reply("как меня зовут?").contains("Аня"));
    assert!(model.reply("сколько мне лет?").contains("25"));
    assert!(model.reply("где я живу?").contains("Казани"));
    let about = model.reply("что ты обо мне знаешь?");
    assert!(about.contains("Аня"), "unexpected answer: {about}");
    assert!(about.contains("Казани"), "unexpected answer: {about}");
}

#[test]
fn followup_without_topic_asks_clarification() {
    let answer = model().reply("расскажи подробнее");
    assert!(
        answer.contains("про что") || answer.contains("о чём именно"),
        "unexpected answer: {answer}"
    );
}

#[test]
fn local_time_without_timezone_words() {
    let answer = model().reply("который час?");
    assert!(answer.contains(':'), "unexpected answer: {answer}");
    assert!(!answer.contains("Гринвич"));
    assert!(!answer.contains("пояс"));
}

#[test]
fn remembers_name_with_typo() {
    let mut model = model();
    model.reply("меня завуут Аня");
    assert!(model.reply("как меня зовут?").contains("Аня"));
}

#[test]
fn mirror_answer_does_not_ask_back_again() {
    let mut model = model();
    model.reply("как дела?");
    let answer = model.reply("я нормально, а ты как?");
    assert!(
        !answer.contains("как твои дела"),
        "unexpected answer: {answer}"
    );
}

#[test]
fn context_report_mentions_window() {
    let mut model = model();
    model.reply("привет");
    let report = model.context_report();
    assert!(report.contains("256000"), "unexpected report: {report}");
}

#[test]
fn answers_several_questions_in_one_message() {
    let answer = model().reply("привет! который час?");
    assert!(answer.contains(':'), "unexpected answer: {answer}");
}

#[test]
fn disabled_search_does_not_use_wikipedia() {
    let mut model = model();
    model.set_search_enabled(false);
    let answer = model.reply("что такое дискорд");
    assert!(!answer.contains("Википедии"), "unexpected answer: {answer}");
    assert!(!answer.contains("Дискордия"), "unexpected answer: {answer}");
    assert!(!answer.contains("discord"), "unexpected answer: {answer}");
}

#[test]
fn disabled_search_does_not_use_explicit_wiki_phrase() {
    let mut model = model();
    model.set_search_enabled(false);
    let answer = model.reply("найди в википедии кошек");
    assert!(!answer.contains("http"), "unexpected answer: {answer}");
}

#[test]
fn creation_question_about_rust_is_not_age_bot() {
    let mut model = model();
    model.set_search_enabled(false);
    let answer = model.reply("Когда создали rust?");
    assert!(!answer.contains("я родилась"), "unexpected answer: {answer}");
    assert!(!answer.contains("Илья запустил"), "unexpected answer: {answer}");
    assert!(answer.to_lowercase().contains("rust"), "unexpected answer: {answer}");
}

#[test]
fn genuine_age_bot_question_still_answered() {
    let answer = model().reply("когда ты родилась");
    assert!(
        answer.contains("молодая")
            || answer.contains("немного")
            || answer.contains("рожден")
            || answer.contains("младенец")
            || answer.contains("года"),
        "unexpected answer: {answer}"
    );
    let answer = model().reply("сколько тебе лет");
    assert!(!answer.contains("Http"), "unexpected answer: {answer}");
}

#[test]
fn disabled_search_still_calculates_and_remembers() {
    let mut model = model();
    model.set_search_enabled(false);
    assert!(model.reply("посчитай 2+2").contains('4'));
    model.reply("меня зовут Аня");
    assert!(model.reply("как меня зовут?").contains("Аня"));
}
