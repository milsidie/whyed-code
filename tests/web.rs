use whyed_code::models::web::{parse_brave_results, parse_lite_results, parse_results};

#[test]
fn parses_duckduckgo_html_results() {
    let html = concat!(
        r#"<div class="result"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fcat&amp;rut=abc">Кошка — домашнее животное</a>"#,
        r#"<a class="result__snippet" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fcat">Домашнее <b>животное</b> &amp; компаньон</a></div>"#,
        r#"<div class="result result--ad"><a class="result__ad" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fads.example.com">Реклама кошек</a></div>"#,
        r#"<div class="result"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fdogs&amp;rut=def">Собака — друг человека</a>"#,
        r#"<a class="result__snippet" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fdogs">Верный питомец</a></div>"#,
    );
    let results = parse_results(html);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].title, "Кошка — домашнее животное");
    assert_eq!(results[0].url, "https://example.com/cat");
    assert!(results[0].snippet.contains("Домашнее животное & компаньон"));
    assert_eq!(results[1].url, "https://example.com/dogs");
}

#[test]
fn parses_lite_results() {
    let html = concat!(
        r#"<table><tr><td><a rel="nofollow" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fmars" class='result-link'>Марс — планета</a></td></tr>"#,
        r#"<tr><td class='result-snippet'>Четвёртая планета от Солнца</td></tr></table>"#,
    );
    let results = parse_lite_results(html);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "Марс — планета");
    assert_eq!(results[0].url, "https://example.com/mars");
    assert_eq!(results[0].snippet, "Четвёртая планета от Солнца");
}

#[test]
fn parses_lite_single_quoted_href() {
    let html = concat!(
        r#"<table><tr><td><a rel="nofollow" href='//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fvenus' class='result-link'>Венера — планета</a></td></tr>"#,
        r#"<tr><td class='result-snippet'>Самая горячая планета</td></tr></table>"#,
    );
    let results = parse_lite_results(html);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].url, "https://example.com/venus");
    assert_eq!(results[0].snippet, "Самая горячая планета");
}

#[test]
fn parses_brave_results() {
    let json = r#"{"web":{"results":[{"title":"Discord — официальный сайт","url":"https://discord.com/","description":"Платформа для голосового и текстового общения"},{"title":"Discord — Википедия","url":"https://ru.wikipedia.org/wiki/Discord","description":"Мессенджер с поддержкой VoIP"}]}}"#;
    let results = parse_brave_results(json);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].url, "https://discord.com/");
    assert!(results[0].snippet.contains("голосового"));
    assert_eq!(results[1].title, "Discord — Википедия");
    assert!(parse_brave_results("{}").is_empty());
    assert!(parse_brave_results("not json").is_empty());
}
