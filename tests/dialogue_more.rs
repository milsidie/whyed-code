use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;

fn model() -> SmallModel {
    let mut model = SmallModel::trained_with_memory(UserMemory::default());
    model.set_search_enabled(false);
    model
}

#[test]
fn spoken_compound_numbers() {
    assert!(model().reply("двадцать пять плюс три").contains("28"));
    assert!(model().reply("тысяча плюс один").contains("1001"));
    assert!(model().reply("посчитай сто минус сорок пять").contains("55"));
    assert!(model().reply("сто двадцать один минус один").contains("120"));
}

#[test]
fn age_in_words_is_learned() {
    let mut model = model();
    model.reply("мне двадцать пять лет");
    assert!(model.reply("сколько мне лет?").contains("25"));
}

#[test]
fn likes_list_with_and_is_learned() {
    let mut model = model();
    model.reply("я люблю чай и кофе");
    let answer = model.reply("что я люблю?");
    assert!(answer.contains("чай"), "unexpected answer: {answer}");
    assert!(answer.contains("кофе"), "unexpected answer: {answer}");
    model.reply("забудь чай");
    let answer = model.reply("что я люблю?");
    assert!(answer.contains("кофе"), "unexpected answer: {answer}");
    assert!(!answer.contains("чай"), "unexpected answer: {answer}");
}

#[test]
fn location_grammar_is_prepositional() {
    let mut model1 = model();
    model1.reply("мой город Москва");
    let answer = model1.reply("где я живу?");
    assert!(answer.contains("в Москве"), "unexpected answer: {answer}");
    let mut model2 = model();
    model2.reply("я из Казани");
    let answer = model2.reply("где я живу?");
    assert!(answer.contains("в Казани"), "unexpected answer: {answer}");
    let mut model3 = model();
    model3.reply("я переехал в Москву");
    let answer = model3.reply("где я живу?");
    assert!(answer.contains("в Москве"), "unexpected answer: {answer}");
}

#[test]
fn forget_with_commas_and_pet_genitive() {
    let mut model1 = model();
    model1.reply("я живу в Казани");
    model1.reply("забудь, пожалуйста, мой город");
    let answer = model1.reply("где я живу?");
    assert!(
        answer.contains("не знаю") || answer.contains("не касались этой темы"),
        "unexpected answer: {answer}"
    );
    let mut model2 = model();
    model2.reply("у меня есть кот Барсик");
    model2.reply("забудь Барсика");
    assert!(!model2.reply("есть ли у меня кот?").contains("Барсик"));
}

#[test]
fn bare_yet_after_joke_gives_new_joke() {
    let mut model = model();
    let first = model.reply("расскажи шутку");
    let second = model.reply("ещё");
    assert_ne!(first, second);
}

#[test]
fn bare_like_asks_what_exactly() {
    let answer = model().reply("мне нравится");
    assert!(answer.contains("Что именно"), "unexpected answer: {answer}");
}

#[test]
fn punctuation_only_invites_text() {
    let answer = model().reply("???");
    assert!(answer.contains("Напишите"), "unexpected answer: {answer}");
}

#[test]
fn tomorrow_and_other_city_time_are_honest() {
    let answer = model().reply("завтра какой день?");
    assert!(answer.contains("Завтра будет"), "unexpected answer: {answer}");
    let answer = model().reply("который час в Москве?");
    assert!(answer.contains("этого компьютера"), "unexpected answer: {answer}");
}

#[test]
fn creator_about_rust_remaps_without_search() {
    let answer = model().reply("кто создал rust?");
    assert!(!answer.contains("разработал Илья"), "unexpected answer: {answer}");
    assert!(answer.to_lowercase().contains("rust"), "unexpected answer: {answer}");
}

#[test]
fn what_is_love_is_not_identity_without_search() {
    let answer = model().reply("что такое любовь?");
    assert!(!answer.contains("Меня зовут Whyed"), "unexpected answer: {answer}");
    assert!(!answer.contains("твоя виртуальная напарница"), "unexpected answer: {answer}");
}

#[test]
fn tell_about_dogs_remaps_to_pets_without_search() {
    let answer = model().reply("расскажи про собак");
    assert!(
        answer.contains("собак") || answer.contains("кош"),
        "unexpected answer: {answer}"
    );
}

#[test]
fn reset_conversation_keeps_memory_but_drops_topic() {
    let mut model = model();
    model.reply("меня зовут Аня, я живу в Казани");
    model.reset_conversation();
    let answer = model.reply("расскажи подробнее");
    assert!(
        answer.contains("про что") || answer.contains("о чём именно") || answer.contains("тему"),
        "unexpected answer: {answer}"
    );
    assert!(model.reply("как меня зовут?").contains("Аня"));
}

#[test]
fn fact_and_request_in_one_clause_both_answered() {
    let answer = model().reply("меня зовут Аня расскажи шутку");
    assert!(answer.contains("Аня"), "unexpected answer: {answer}");
    let markers = ["Программист", "Хэллоуин", "магазин", "детектив", "кофе в код", "Два байта", "бледный"];
    assert!(
        markers.iter().any(|marker| answer.contains(marker)),
        "unexpected answer: {answer}"
    );
}

#[test]
fn turns_pluralization() {
    let answer = model().reply("сколько сообщений?");
    assert!(answer.contains("1 сообщение"), "unexpected answer: {answer}");
    assert!(!answer.contains("1 сообщений"), "unexpected answer: {answer}");
}

#[test]
fn time_date_plus_joke_in_one_sentence() {
    let answer = model().reply("Сколько времени и какой сегодня день, а ещё расскажи шутку?");
    assert!(answer.contains(':'), "unexpected answer: {answer}");
    let markers = [
        "Программист",
        "Хэллоуин",
        "магазин",
        "детектив",
        "кофе в код",
        "Два байта",
        "бледный",
    ];
    assert!(
        markers.iter().any(|marker| answer.contains(marker)),
        "unexpected answer: {answer}"
    );
}

#[test]
fn new_topics_answer_on_topic() {
    let answer = model().reply("ты красивая");
    assert!(
        answer.contains("спасибо") || answer.contains("Спасибо"),
        "unexpected answer: {answer}"
    );
    let answer = model().reply("напиши стихотворение");
    assert!(
        answer.contains('\n') || answer.contains("тему"),
        "unexpected answer: {answer}"
    );
    assert_eq!(
        model().predicted_intent("как сварить борщ?").map(|(name, _)| name),
        Some("cooking")
    );
    let answer = model().reply("ты скучаешь по мне?");
    assert!(
        answer.contains("скучаю") || answer.contains("Скучаю"),
        "unexpected answer: {answer}"
    );
    assert_eq!(
        model().predicted_intent("мне тревожно").map(|(name, _)| name),
        Some("anxiety_support")
    );
}
