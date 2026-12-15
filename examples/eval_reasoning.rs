use std::collections::BTreeMap;
use std::path::PathBuf;

use whyed_code::models::knowledge::{NodeKind, Provenance, RelationType};
use whyed_code::models::learning::LearnedStore;
use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;

fn kind_for(label: &str) -> NodeKind {
    if label.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
        NodeKind::Entity
    } else {
        NodeKind::Concept
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dataset_path = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tests/golden/reasoning.jsonl"));
    let Ok(content) = std::fs::read_to_string(&dataset_path) else {
        eprintln!("cannot read {}", dataset_path.display());
        std::process::exit(1);
    };
    let mut totals: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut failed = 0usize;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(text) = value["text"].as_str() else {
            continue;
        };
        let kind = value["kind"].as_str().unwrap_or("unknown").to_string();
        let mut model = SmallModel::trained_with_memory_and_learned(
            UserMemory::default(),
            LearnedStore::in_memory(),
        );
        model.set_search_enabled(false);
        model.set_sre_enabled(true);
        let soft = kind.contains("soft");
        if let Some(seed) = value["seed"].as_array() {
            for entry in seed {
                let (Some(s), Some(p), Some(o)) = (
                    entry["s"].as_str(),
                    entry["p"].as_str(),
                    entry["o"].as_str(),
                ) else {
                    continue;
                };
                let Some(relation) = RelationType::from_name(p) else {
                    continue;
                };
                let weight = entry["w"].as_f64().unwrap_or(0.9) as f32;
                let provenance = if soft {
                    Provenance::Wiki {
                        title: "Кошка".to_string(),
                        url: "https://ru.wikipedia.org/wiki/Кошка".to_string(),
                    }
                } else {
                    Provenance::Hardcoded
                };
                model.knowledge_graph_mut().add_triplet(
                    s,
                    relation,
                    o,
                    kind_for(s),
                    kind_for(o),
                    weight,
                    provenance,
                    None,
                );
            }
        }
        let answer = model.reply(text);
        let mut ok = true;
        if let Some(list) = value["expect_contains"].as_array() {
            for needle in list.iter().filter_map(|v| v.as_str()) {
                if !answer.contains(needle) {
                    ok = false;
                    println!(
                        "FAIL kind={} text={:?} missing {:?} in {:?}",
                        kind, text, needle, answer
                    );
                }
            }
        }
        if let Some(list) = value["expect_absent"].as_array() {
            for needle in list.iter().filter_map(|v| v.as_str()) {
                if answer.contains(needle) {
                    ok = false;
                    println!(
                        "FAIL kind={} text={:?} forbidden {:?} in {:?}",
                        kind, text, needle, answer
                    );
                }
            }
        }
        let entry = totals.entry(kind.clone()).or_insert((0, 0));
        entry.0 += 1;
        if ok {
            entry.1 += 1;
        } else {
            failed += 1;
        }
    }
    for (kind, (total, passed)) in &totals {
        println!("kind={} total={} passed={}", kind, total, passed);
    }
    if failed > 0 {
        std::process::exit(2);
    }
}
