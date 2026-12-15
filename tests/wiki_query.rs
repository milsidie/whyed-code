use whyed_code::models::small::wiki_query::{
    content_tokens, explicit_topic_query, explicit_web_query, explicit_wiki_query, flags_from_text,
    generic_wiki_query,
};
use whyed_code::models::wikipedia::{DetailLevel, WikiAspect, WikiStyle};

#[test]
fn extracts_explicit_wiki_query() {
    assert_eq!(
        explicit_wiki_query("найди в википедии про Казань").as_deref(),
        Some("Казань")
    );
    assert_eq!(
        explicit_wiki_query("расскажи про Эйфелеву башню в википедии").as_deref(),
        Some("Эйфелеву башню")
    );
    assert_eq!(
        explicit_wiki_query("поищи информацию о Лермонтове").as_deref(),
        Some("Лермонтове")
    );
}

#[test]
fn does_not_treat_plain_search_as_wiki() {
    assert_eq!(explicit_wiki_query("найди баг в коде"), None);
}

#[test]
fn extracts_generic_wiki_query() {
    assert_eq!(
        generic_wiki_query("что такое фотосинтез?").as_deref(),
        Some("фотосинтез")
    );
    assert_eq!(
        generic_wiki_query("расскажи про Лермонтова").as_deref(),
        Some("Лермонтова")
    );
}

#[test]
fn detects_detail_levels_and_modes() {
    let detailed = flags_from_text("Расскажи подробнее о кошках");
    assert_eq!(detailed.level_hint, Some(DetailLevel::Detailed));
    assert!(detailed.expansion);

    let maximal =
        flags_from_text("Можешь объяснить максимально подробно, как работает фотосинтез?");
    assert_eq!(maximal.level_hint, Some(DetailLevel::Maximal));
    assert_eq!(maximal.aspect, WikiAspect::Functioning);
    assert!(maximal.explain);

    let simple = flags_from_text("Объясни простыми словами пошагово");
    assert!(simple.simple);
    assert!(simple.stepwise);
}

#[test]
fn detects_aspect_questions() {
    assert_eq!(
        flags_from_text("А чем они питаются?").aspect,
        WikiAspect::Food
    );
    assert_eq!(
        flags_from_text("А какие существуют породы?").aspect,
        WikiAspect::Types
    );
    assert_eq!(
        flags_from_text("Какая у него история?").aspect,
        WikiAspect::History
    );
}

#[test]
fn extracts_topics_from_detail_requests() {
    assert_eq!(
        explicit_topic_query("расскажи подробнее о кошках").as_deref(),
        Some("кошках")
    );
    assert_eq!(
        explicit_topic_query("как работает фотосинтез").as_deref(),
        Some("фотосинтез")
    );
    assert_eq!(explicit_topic_query("расскажи подробнее"), None);
    assert_eq!(explicit_topic_query("а чем они питаются"), None);
    assert_eq!(
        explicit_topic_query("расскажи поподробнее об руинах").as_deref(),
        Some("руинах")
    );
    assert_eq!(
        explicit_topic_query("расскажи с юмором про кошек").as_deref(),
        Some("кошек")
    );
}

#[test]
fn followup_phrases_have_no_content_tokens() {
    assert!(content_tokens("расскажи подробнее").is_empty());
    assert!(content_tokens("а чем они питаются?").is_empty());
    assert!(content_tokens("продолжай").is_empty());
    assert!(!content_tokens("ещё шутку").is_empty());
    assert!(content_tokens("расскажи более подробнее").is_empty());
    assert!(content_tokens("разложи по полочкам").is_empty());
}

#[test]
fn detects_styles() {
    assert_eq!(
        flags_from_text("расскажи академическим языком про кошек").style,
        WikiStyle::Academic
    );
    let child = flags_from_text("объясни как для ребенка");
    assert_eq!(child.style, WikiStyle::Child);
    assert!(child.simple);
    assert_eq!(
        flags_from_text("расскажи с юмором").style,
        WikiStyle::Humorous
    );
    assert_eq!(
        flags_from_text("расскажи неформально со сленгом").style,
        WikiStyle::Slang
    );
    assert_eq!(
        flags_from_text("расскажи разговорным стилем").style,
        WikiStyle::Conversational
    );
    assert!(content_tokens("а теперь расскажи академическим языком").is_empty());
}

#[test]
fn extracts_web_queries() {
    assert_eq!(
        explicit_web_query("найди в интернете про кошек").as_deref(),
        Some("кошек")
    );
    assert_eq!(
        explicit_web_query("загугли Эйфелева башня").as_deref(),
        Some("Эйфелева башня")
    );
    assert_eq!(explicit_web_query("расскажи про кошек"), None);
    assert_eq!(
        explicit_web_query("Найди в инетернете что такое дискорд.").as_deref(),
        Some("дискорд")
    );
    assert_eq!(
        explicit_web_query("найди в интернете что такое дискорд").as_deref(),
        Some("дискорд")
    );
}

#[test]
fn who_are_plural_extracts_topic() {
    assert_eq!(
        generic_wiki_query("Кто такие программисты?").as_deref(),
        Some("программисты")
    );
}

#[test]
fn extracts_creation_history_topics() {
    assert_eq!(
        explicit_topic_query("Когда создали rust?").as_deref(),
        Some("rust")
    );
    assert_eq!(
        explicit_topic_query("когда придумали телефон").as_deref(),
        Some("телефон")
    );
    assert_eq!(
        explicit_topic_query("кто создал язык программирования Rust").as_deref(),
        Some("язык программирования Rust")
    );
    assert_eq!(
        explicit_topic_query("в каком году появился интернет").as_deref(),
        Some("интернет")
    );
    assert_eq!(explicit_topic_query("когда ты родилась"), None);
    assert_eq!(
        flags_from_text("Когда создали rust?").aspect,
        WikiAspect::History
    );
    assert_eq!(
        flags_from_text("кто создал Rust").aspect,
        WikiAspect::Creator
    );
}

#[test]
fn pronoun_aspect_followups_have_no_content() {
    assert!(content_tokens("а что он ест?").is_empty());
    assert!(content_tokens("а где он живёт?").is_empty());
    assert!(content_tokens("из чего он состоит?").is_empty());
    assert!(content_tokens("когда он появился?").is_empty());
}

#[test]
fn detail_words_levels_and_topics() {
    assert_eq!(
        flags_from_text("объясни подробно про фотосинтез").level_hint,
        Some(DetailLevel::Detailed)
    );
    assert_eq!(
        flags_from_text("объясни для детей про кошек").style,
        WikiStyle::Child
    );
    assert_eq!(
        explicit_topic_query("кратко расскажи про кошек").as_deref(),
        Some("кошек")
    );
}

#[test]
fn web_query_variants() {
    assert_eq!(
        explicit_web_query("спроси в интернете про кошек").as_deref(),
        Some("кошек")
    );
    assert_eq!(
        explicit_web_query("найди в инете про кошек").as_deref(),
        Some("кошек")
    );
    assert_eq!(
        explicit_wiki_query("найди в вики кошки").as_deref(),
        Some("кошки")
    );
}

#[test]
fn generic_rejects_verb_fragment() {
    assert_eq!(generic_wiki_query("Скажи"), None);
    assert_eq!(generic_wiki_query("руины"), None);
}

#[test]
fn single_reaction_words_are_not_wiki_queries() {
    assert_eq!(generic_wiki_query("ужас"), None);
    assert_eq!(generic_wiki_query("расскажи более подробнее"), None);
    assert_eq!(generic_wiki_query("Руины").as_deref(), Some("Руины"));
}
