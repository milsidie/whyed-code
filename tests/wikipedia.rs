use whyed_code::models::wikipedia::text::{
    clean_wiki_text, consonant_stem, parse_sections, split_sentences, wiki_url,
};
use whyed_code::models::wikipedia::{
    article_from_pages, compose_summary, load_article_cache, save_article_cache, DetailLevel,
    ExtractPage, WikiArticle, WikiAspect, WikiMiss, WikiRequest, WikiSection, WikiStyle,
};

fn sample_article() -> WikiArticle {
    WikiArticle {
        title: "Кошка".to_string(),
        url: wiki_url("Кошка"),
        sections: vec![
            WikiSection {
                heading: String::new(),
                text: "Кошки — домашние животные. Они живут рядом с людьми уже много веков. Их предки были дикими хищниками."
                    .to_string(),
            },
            WikiSection {
                heading: "Питание".to_string(),
                text: "Кошки питаются мясом и рыбой. Они охотятся на грызунов и птиц. В домашних условиях им дают специальный корм. В природе кошки также пьют воду и иногда едят траву."
                    .to_string(),
            },
            WikiSection {
                heading: "История".to_string(),
                text: "Одомашнивание кошек произошло в древности. Люди заметили, что кошки помогают справляться с грызунами."
                    .to_string(),
            },
        ],
    }
}

#[test]
fn cleans_html_and_entities() {
    assert_eq!(
        clean_wiki_text(
            "<span class=\"searchmatch\">Каза\u{0301}нь</span> [qazan] &amp; Татарстан"
        ),
        "Казань & Татарстан"
    );
}

#[test]
fn parses_sections_with_parent_heading() {
    let text = "Первый длинный абзац про кошек, который продолжается дальше.\n\nПороды\n\nДлинношёрстные\nПерсидская кошка имеет круглое тело и длинную шерсть.";
    let sections = parse_sections(text);
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[1].heading, "Породы: Длинношёрстные");
    assert!(sections[1].text.contains("Персидская кошка"));
}

#[test]
fn detailed_general_skips_covered_intro() {
    let article = sample_article();
    let request = WikiRequest {
        level: DetailLevel::Detailed,
        ..WikiRequest::default()
    };
    let summary = compose_summary(
        &article,
        &request,
        0,
        &["Кошки — домашние животные.".to_string()],
    )
    .unwrap();
    assert!(!summary.summary.contains("Кошки — домашние животные."));
    assert!(summary.summary.contains("Питание:"));
    assert!(summary.summary.contains("охотятся на грызунов"));
}

#[test]
fn aspect_selects_food_sentences() {
    let article = sample_article();
    let request = WikiRequest {
        aspect: WikiAspect::Food,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.contains("питаются мясом"));
    assert!(!summary.summary.contains("Одомашнивание"));
}

#[test]
fn empty_article_is_insufficient() {
    let article = WikiArticle {
        title: "Пустая".to_string(),
        url: wiki_url("Пустая"),
        sections: vec![],
    };
    assert!(matches!(
        compose_summary(&article, &WikiRequest::default(), 0, &[]),
        Err(WikiMiss::Insufficient)
    ));
}

#[test]
fn skips_list_like_sentences() {
    let article = WikiArticle {
        title: "Система".to_string(),
        url: wiki_url("Система"),
        sections: vec![
            WikiSection {
                heading: String::new(),
                text: "Система является большой и сложной. Она включает много разных частей."
                    .to_string(),
            },
            WikiSection {
                heading: "Состав".to_string(),
                text: "Солнце Межпланетная Среда Внутренняя Область Планеты Марс Юпитер Сатурн Нептун. Солнце является центральной звездой системы и удерживает планеты на орбитах."
                    .to_string(),
            },
        ],
    };
    let request = WikiRequest {
        level: DetailLevel::Maximal,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(!summary.summary.contains("Межпланетная Среда Внутренняя"));
    assert!(summary.summary.contains("центральной звездой"));
}

#[test]
fn does_not_split_on_abbreviations() {
    let sentences =
        split_sentences("Кошки живут ок. 10 тыс. лет рядом с людьми. Они охотятся на грызунов.");
    assert_eq!(sentences.len(), 2);
    assert!(sentences[0].contains("ок. 10 тыс. лет"));
    let greek = split_sentences("Фотосинтез (от др.-греч. свет) — процесс. Он идёт дальше.");
    assert_eq!(greek.len(), 2);
    assert!(greek[0].contains("др.-греч. свет"));
    let latin = split_sentences("Кошка (лат. Felis catus) — домашнее животное. Она спит.");
    assert_eq!(latin.len(), 2);
    assert!(latin[0].contains("Felis catus"));
}

#[test]
fn aspect_uses_parent_heading_for_subsections() {
    let article = WikiArticle {
        title: "Кошка".to_string(),
        url: wiki_url("Кошка"),
        sections: vec![
            WikiSection {
                heading: String::new(),
                text: "Кошки — домашние животные. Они живут рядом с людьми уже много веков."
                    .to_string(),
            },
            WikiSection {
                heading: "Породы".to_string(),
                text: "Породы кошек можно разделить на длинношёрстные и короткошёрстные группы."
                    .to_string(),
            },
            WikiSection {
                heading: "Длинношёрстные".to_string(),
                text: "Персидская кошка имеет круглое тело и очень длинную шерсть. Она считается одной из самых старых пород."
                    .to_string(),
            },
        ],
    };
    let request = WikiRequest {
        aspect: WikiAspect::Types,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.contains("Персидская кошка"));
}

#[test]
fn stepwise_render_uses_new_lines() {
    let article = sample_article();
    let request = WikiRequest {
        stepwise: true,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.starts_with("\n1. "));
    assert!(summary.summary.contains("\n2. "));
}

#[test]
fn simple_style_replaces_academic_words() {
    let article = WikiArticle {
        title: "Фотосинтез".to_string(),
        url: wiki_url("Фотосинтез"),
        sections: vec![WikiSection {
            heading: String::new(),
            text: "Фотосинтез осуществляется в хлоропластах листьев. Он преобразует энергию света в сахар."
                .to_string(),
        }],
    };
    let request = WikiRequest {
        style: WikiStyle::Simple,
        simple: true,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.contains("происходит в хлоропластах"));
    assert!(summary.summary.contains("превращает энергию"));
}

#[test]
fn academic_style_keeps_original_words() {
    let article = WikiArticle {
        title: "Фотосинтез".to_string(),
        url: wiki_url("Фотосинтез"),
        sections: vec![WikiSection {
            heading: String::new(),
            text: "Фотосинтез осуществляется в хлоропластах листьев. Он преобразует энергию света в сахар."
                .to_string(),
        }],
    };
    let request = WikiRequest {
        style: WikiStyle::Academic,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.contains("осуществляется"));
    assert!(summary.summary.contains("преобразует"));
}

#[test]
fn child_style_skips_long_sentences() {
    let long_sentence = format!(
        "А ещё у кошки есть{}длинное предложение про всё на свете каждый день.",
        " очень".repeat(30)
    );
    let article = WikiArticle {
        title: "Кошка".to_string(),
        url: wiki_url("Кошка"),
        sections: vec![WikiSection {
            heading: String::new(),
            text: format!(
                "Кошка — домашнее животное. {} Конечности пальцеходящие и проаилурус относятся к переходным формам. Она любит спать и играть.",
                long_sentence
            ),
        }],
    };
    let request = WikiRequest {
        style: WikiStyle::Child,
        simple: true,
        ..WikiRequest::default()
    };
    let summary = compose_summary(&article, &request, 0, &[]).unwrap();
    assert!(summary.summary.contains("любит спать"));
    assert!(!summary.summary.contains("про всё на свете"));
    assert!(!summary.summary.contains("пальцеходящие"));
}

#[test]
fn consonant_stem_matches_inflected_forms() {
    assert_eq!(consonant_stem("кошка"), "кшк");
    assert_eq!(consonant_stem("кошки"), "кшк");
    assert_eq!(consonant_stem("кошек"), "кшк");
    assert_ne!(consonant_stem("кошелёк"), "кшк");
    assert_ne!(consonant_stem("Кошен"), "кшк");
}

#[test]
fn encodes_title_for_url() {
    assert_eq!(
        wiki_url("Эйфелева башня"),
        "https://ru.wikipedia.org/wiki/%D0%AD%D0%B9%D1%84%D0%B5%D0%BB%D0%B5%D0%B2%D0%B0_%D0%B1%D0%B0%D1%88%D0%BD%D1%8F"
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

#[test]
fn discord_query_does_not_pick_discordia() {
    let pages = vec![
        extract_page(
            "Discord",
            1,
            "Discord — бесплатное приложение для голосовой связи, обмена сообщениями и организации сообществ. Платформа поддерживает текст, голос и видео для серверов пользователей.",
        ),
        extract_page(
            "Дискордия",
            2,
            "Дискордия — название в латинских переводах греческой богини раздора Эриды, спутница Беллоны при изображении битвы. Персонифицируется как разрушительное начало в разных традициях.",
        ),
    ];
    let article = article_from_pages(&pages, "дискорд").unwrap();
    assert_eq!(article.title, "Discord");
}

#[test]
fn exact_title_beats_earlier_related_article() {
    let pages = vec![
        extract_page(
            "Кошки",
            1,
            "Кошки — сборник статей о домашних животных и уходе за ними в разных источниках и справочных материалах по теме.",
        ),
        extract_page(
            "Кошка",
            2,
            "Кошка — домашнее животное, одно из наиболее популярных питомцев человека. Она относится к семейству кошачьих и известна самостоятельным характером.",
        ),
    ];
    let article = article_from_pages(&pages, "кошка").unwrap();
    assert_eq!(article.title, "Кошка");
}

#[test]
fn article_cache_roundtrip() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "whyed-wiki-cache-test-{}-{}",
        std::process::id(),
        nanos
    ));
    let article = WikiArticle {
        title: "Кошка".to_string(),
        url: wiki_url("Кошка"),
        sections: vec![WikiSection {
            heading: String::new(),
            text: "Кошка — домашнее животное.".to_string(),
        }],
    };
    save_article_cache(&dir, "кошка", &article, false);
    let loaded = load_article_cache(&dir, "кошка", false, 3600).unwrap();
    assert_eq!(loaded.title, "Кошка");
    assert_eq!(loaded.sections[0].text, "Кошка — домашнее животное.");
    assert!(load_article_cache(&dir, "кошка", true, 3600).is_none());
    assert!(load_article_cache(&dir, "собака", false, 3600).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exact_disambiguation_title_does_not_beat_main_article() {
    let pages = vec![
        extract_page(
            "Rust (язык программирования)",
            1,
            "Rust — мультипарадигменный компилируемый язык программирования общего назначения. Он ориентирован на безопасность, параллельность и скорость выполнения программ разного уровня сложности.",
        ),
        extract_page(
            "Rust",
            2,
            "Rust:\n\nRust — язык программирования.\nRust — компьютерная игра.\n\n\nСм. также\n\nРаст\nРуст",
        ),
    ];
    let article = article_from_pages(&pages, "rust").unwrap();
    assert_eq!(article.title, "Rust (язык программирования)");
}
