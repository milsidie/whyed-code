use std::collections::BTreeMap;
use std::path::PathBuf;

use whyed_code::models::learning::LearnedStore;
use whyed_code::models::memory::UserMemory;
use whyed_code::models::small::SmallModel;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dataset_path = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tests/golden/intents.jsonl"));
    let learned = match args.get(2) {
        Some(path) => LearnedStore::load_from(PathBuf::from(path)),
        None => LearnedStore::in_memory(),
    };
    let mut model =
        SmallModel::trained_with_memory_and_learned(UserMemory::default(), learned);
    model.set_search_enabled(false);

    let Ok(content) = std::fs::read_to_string(&dataset_path) else {
        eprintln!("cannot read {}", dataset_path.display());
        std::process::exit(1);
    };

    let mut total = 0usize;
    let mut intent_total = 0usize;
    let mut intent_correct = 0usize;
    let mut oos_total = 0usize;
    let mut oos_correct = 0usize;
    let mut confusions: BTreeMap<String, usize> = BTreeMap::new();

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
        let expect = value["expect"].as_str().map(String::from);
        let predicted = model.predicted_intent(text).map(|(name, _score)| name);
        total += 1;
        match &expect {
            Some(expected) => {
                intent_total += 1;
                if predicted == Some(expected.as_str()) {
                    intent_correct += 1;
                } else {
                    let key = format!(
                        "{} -> {}",
                        expected,
                        predicted.unwrap_or("<none>")
                    );
                    *confusions.entry(key).or_insert(0) += 1;
                }
            }
            None => {
                oos_total += 1;
                match predicted {
                    None => {
                        oos_correct += 1;
                    }
                    Some(name) => {
                        let key = format!("<oos> -> {}", name);
                        *confusions.entry(key).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    let intent_accuracy = if intent_total == 0 {
        0.0
    } else {
        intent_correct as f64 / intent_total as f64
    };
    let oos_recall = if oos_total == 0 {
        0.0
    } else {
        oos_correct as f64 / oos_total as f64
    };
    println!("total={}", total);
    println!("intent_total={} intent_correct={} accuracy={:.3}", intent_total, intent_correct, intent_accuracy);
    println!("oos_total={} oos_correct={} oos_recall={:.3}", oos_total, oos_correct, oos_recall);
    let mut sorted: Vec<(&String, &usize)> = confusions.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (key, count) in sorted.iter().take(30) {
        println!("confusion {} x{}", key, count);
    }
}
