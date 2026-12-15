use std::time::Duration;

use crate::models::wikipedia::text::clean_wiki_text;

const SEARCH_URL: &str = "https://html.duckduckgo.com/html/";
const LITE_URL: &str = "https://lite.duckduckgo.com/lite/";
const USER_AGENT: &str = concat!(
    "Whyed-Code/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/milsidie)"
);
const BRAVE_URL: &str = "https://api.search.brave.com/res/v1/web/search";

#[derive(Clone)]
pub struct WebResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

pub enum WebError {
    Unavailable,
}

fn fetch_text(
    client: &reqwest::blocking::Client,
    url: &str,
    query: &str,
) -> Result<String, WebError> {
    let response = client
        .get(url)
        .query(&[("q", query)])
        .send()
        .map_err(|_| WebError::Unavailable)?;
    if !response.status().is_success() {
        return Err(WebError::Unavailable);
    }
    response.text().map_err(|_| WebError::Unavailable)
}

fn is_blocked_page(html: &str) -> bool {
    html.contains("anomaly") || html.contains("captcha")
}

pub fn search(query: &str) -> Result<Option<Vec<WebResult>>, WebError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(None);
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|_| WebError::Unavailable)?;

    if let Ok(key) = std::env::var("BRAVE_API_KEY") {
        let key = key.trim();
        if !key.is_empty() {
            if let Ok(Some(results)) = brave_search(&client, query, key) {
                return Ok(Some(results));
            }
        }
    }

    let mut primary_unavailable = false;
    if let Ok(html) = fetch_text(&client, SEARCH_URL, query) {
        if is_blocked_page(&html) {
            primary_unavailable = true;
        } else {
            let results = parse_results(&html);
            if !results.is_empty() {
                return Ok(Some(results));
            }
        }
    } else {
        primary_unavailable = true;
    }

    match fetch_text(&client, LITE_URL, query) {
        Ok(html) => {
            if !is_blocked_page(&html) {
                let results = parse_lite_results(&html);
                if !results.is_empty() {
                    return Ok(Some(results));
                }
            } else {
                primary_unavailable = true;
            }
        }
        Err(_) => {
            primary_unavailable = true;
        }
    }

    if primary_unavailable {
        Err(WebError::Unavailable)
    } else {
        Ok(None)
    }
}

pub fn parse_lite_results(html: &str) -> Vec<WebResult> {
    let mut results: Vec<WebResult> = Vec::new();
    let mut from = 0usize;

    while let Some(relative) = html[from..].find("result-link") {
        let anchor_class = from + relative;
        let Some(tag_start) = html[..anchor_class].rfind("<a") else {
            break;
        };
        let Some(tag_end_rel) = html[anchor_class..].find('>') else {
            break;
        };
        let tag_end = anchor_class + tag_end_rel;
        let href = extract_attr(&html[tag_start..tag_end], "href=\"")
            .or_else(|| {
                extract_attr(&html[tag_start..tag_end], "href='")
                    .map(|v| v.trim_end_matches('\'').to_string())
            })
            .unwrap_or_default();
        let title_start = tag_end + 1;
        let Some(title_end_rel) = html[title_start..].find("</a>") else {
            break;
        };
        let title_end = title_start + title_end_rel;
        let title = clean_wiki_text(&html[title_start..title_end]);
        let url = decode_redirect(&href);

        let snippet = html[title_end..]
            .find("result-snippet")
            .and_then(|snippet_rel| {
                let snippet_class = title_end + snippet_rel;
                let gt_rel = html[snippet_class..].find('>')?;
                let start = snippet_class + gt_rel + 1;
                let end_rel = html[start..].find("</td>")?;
                Some(clean_wiki_text(&html[start..start + end_rel]))
            })
            .unwrap_or_default();

        if !title.is_empty()
            && !url.is_empty()
            && !results.iter().any(|entry: &WebResult| entry.url == url)
        {
            results.push(WebResult {
                title,
                url,
                snippet,
            });
        }
        if results.len() >= 3 {
            break;
        }
        from = title_end + 4;
    }

    results
}

pub fn parse_results(html: &str) -> Vec<WebResult> {
    let mut results: Vec<WebResult> = Vec::new();
    let mut from = 0usize;

    while let Some(relative) = html[from..].find("class=\"result__a\"") {
        let anchor_class = from + relative;
        let Some(tag_start) = html[..anchor_class].rfind("<a") else {
            break;
        };
        let Some(tag_end_rel) = html[anchor_class..].find('>') else {
            break;
        };
        let tag_end = anchor_class + tag_end_rel;
        let href = extract_attr(&html[tag_start..tag_end], "href=\"").unwrap_or_default();
        let title_start = tag_end + 1;
        let Some(title_end_rel) = html[title_start..].find("</a>") else {
            break;
        };
        let title_end = title_start + title_end_rel;
        let title = clean_wiki_text(&html[title_start..title_end]);
        let url = decode_redirect(&href);

        let snippet = html[title_end..]
            .find("class=\"result__snippet\"")
            .and_then(|snippet_rel| {
                let snippet_class = title_end + snippet_rel;
                let gt_rel = html[snippet_class..].find('>')?;
                let start = snippet_class + gt_rel + 1;
                let end_rel = html[start..].find("</a>")?;
                Some(clean_wiki_text(&html[start..start + end_rel]))
            })
            .unwrap_or_default();

        if !title.is_empty()
            && !url.is_empty()
            && !results.iter().any(|entry: &WebResult| entry.url == url)
        {
            results.push(WebResult {
                title,
                url,
                snippet,
            });
        }
        if results.len() >= 3 {
            break;
        }
        from = title_end + 4;
    }

    results
}

fn extract_attr(segment: &str, attribute: &str) -> Option<String> {
    let start = segment.find(attribute)? + attribute.len();
    let quote = attribute.chars().last()?;
    let end = segment[start..].find(quote)?;
    Some(segment[start..start + end].to_string())
}

pub fn parse_brave_results(text: &str) -> Vec<WebResult> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(results) = value["web"]["results"].as_array() else {
        return Vec::new();
    };
    let mut out: Vec<WebResult> = Vec::new();
    for item in results {
        let title = clean_wiki_text(item["title"].as_str().unwrap_or_default());
        let url = item["url"].as_str().unwrap_or_default().trim().to_string();
        let snippet = clean_wiki_text(item["description"].as_str().unwrap_or_default());
        if title.is_empty() || url.is_empty() {
            continue;
        }
        if out.iter().any(|entry: &WebResult| entry.url == url) {
            continue;
        }
        out.push(WebResult {
            title,
            url,
            snippet,
        });
        if out.len() >= 3 {
            break;
        }
    }
    out
}

fn brave_search(
    client: &reqwest::blocking::Client,
    query: &str,
    key: &str,
) -> Result<Option<Vec<WebResult>>, WebError> {
    let response = client
        .get(BRAVE_URL)
        .query(&[("q", query), ("count", "3")])
        .header("X-Subscription-Token", key)
        .header("Accept", "application/json")
        .send()
        .map_err(|_| WebError::Unavailable)?;
    if !response.status().is_success() {
        return Err(WebError::Unavailable);
    }
    let text = response.text().map_err(|_| WebError::Unavailable)?;
    let results = parse_brave_results(&text);
    if results.is_empty() {
        Ok(None)
    } else {
        Ok(Some(results))
    }
}

fn decode_redirect(href: &str) -> String {
    let href = href.trim();
    if let Some(position) = href.find("uddg=") {
        let mut value = &href[position + 5..];
        if let Some(amp) = value.find('&') {
            value = &value[..amp];
        }
        return percent_decode(value);
    }
    if let Some(rest) = href.strip_prefix("//") {
        format!("https://{}", rest)
    } else {
        href.to_string()
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
