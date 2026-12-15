use whyed_code::models::memory::UserMemory;
use whyed_code::models::neuro_rust::{explain_code, generate, scan_dangerous};
use whyed_code::models::rust_kb_loader::{keyword_info, load_rust_kb, type_info};
use whyed_code::models::small::SmallModel;

fn fresh_model() -> SmallModel {
    let mut model = SmallModel::trained_with_memory(UserMemory::default());
    model.set_search_enabled(false);
    model
}

const KEYWORDS: &[&str] = &[
    "fn", "main", "impl", "struct", "use", "let", "const", "mut", "if", "else", "match", "loop",
    "while", "for", "break", "continue", "return", "pub", "mod", "enum", "trait",
];

const TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "isize", "usize", "f32", "f64", "bool",
    "char", "str", "String", "Vec", "Option", "Result", "Some", "None", "Ok", "Err",
];

#[test]
fn kb_contains_all_keywords_and_types() {
    let kb = load_rust_kb();
    assert!(!kb.keywords.is_empty());
    assert!(!kb.types.is_empty());
    assert!(!kb.patterns.is_empty());
    for keyword in KEYWORDS {
        let info = keyword_info(keyword).unwrap_or_else(|| panic!("missing keyword {keyword}"));
        assert!(!info.description.is_empty(), "empty description for {keyword}");
    }
    for ty in TYPES {
        let info = type_info(ty).unwrap_or_else(|| panic!("missing type {ty}"));
        assert!(!info.description.is_empty(), "empty description for {ty}");
    }
    let option = type_info("Option").unwrap();
    assert!(option.methods.contains(&"unwrap_or".to_string()));
    let vec_info = type_info("Vec").unwrap();
    assert!(vec_info.methods.contains(&"push".to_string()));
    let result_info = type_info("Result").unwrap();
    assert!(result_info.methods.iter().any(|m| m == "?"));
}

#[test]
fn generate_bubble_sort_checklist() {
    let generated = generate("Напиши функцию сортировки пузырьком на Rust").unwrap();
    assert_eq!(generated.pattern_id, "bubble_sort");
    assert!(generated.code.contains("fn bubble_sort"));
    assert!(generated.code.contains("&mut [i32]"));
    assert!(generated.code.contains("for "));
    assert!(generated.code.contains(".swap("));
    assert!(generated.code.contains("values[j + 1]"));
    assert!(scan_dangerous(&generated.code).is_empty());
}

#[test]
fn generate_calculator_cli_checklist() {
    let generated = generate("Сделай простой калькулятор CLI на Rust").unwrap();
    assert_eq!(generated.pattern_id, "calculator_cli");
    assert!(generated.code.contains("stdin"));
    assert!(generated.code.contains("f64"));
    assert!(generated.code.contains("parse()"));
    for op in ["\"+\"", "\"-\"", "\"*\"", "\"/\""] {
        assert!(generated.code.contains(op), "missing operator {op}");
    }
    assert!(generated.code.contains("match"));
}

#[test]
fn generate_axum_server() {
    let generated = generate("напиши axum сервер").unwrap();
    assert_eq!(generated.pattern_id, "axum_server");
    assert!(generated.code.contains("Router"));
    assert!(generated.code.contains("async fn"));
    assert!(generated.code.contains("axum::serve"));
    assert!(generated.code.contains("TcpListener"));
    assert!(generated.code.contains("get("));
    assert!(scan_dangerous(&generated.code).is_empty());
}

#[test]
fn generate_snake_game() {
    let generated = generate("напиши игру змейка на tui-rs").unwrap();
    assert_eq!(generated.pattern_id, "snake_game");
    assert!(generated.code.contains("struct Game"));
    assert!(generated.code.contains("loop"));
    assert!(generated.code.contains("fn step"));
    assert!(generated.code.contains("VecDeque"));
    assert!(scan_dangerous(&generated.code).is_empty());
}

#[test]
fn generate_other_patterns() {
    let json = generate("напиши парсер json на rust").unwrap();
    assert_eq!(json.pattern_id, "json_parser");
    assert!(json.code.contains("Deserialize"));
    assert!(json.code.contains("serde_json::from_str"));

    let http = generate("сделай http клиент на reqwest").unwrap();
    assert_eq!(http.pattern_id, "http_client");
    assert!(http.code.contains("reqwest::get"));

    let threads = generate("пример многопоточности на rust с thread").unwrap();
    assert_eq!(threads.pattern_id, "threads");
    assert!(threads.code.contains("thread::spawn"));
    assert!(threads.code.contains(".join()"));

    let list = generate("реализуй связный список на rust").unwrap();
    assert_eq!(list.pattern_id, "linked_list");
    assert!(list.code.contains("Option<Box<Node>>"));

    let tree = generate("сделай бинарное дерево поиска на rust").unwrap();
    assert_eq!(tree.pattern_id, "binary_tree");
    assert!(tree.code.contains("TreeNode"));
    assert!(tree.code.contains("Rc<RefCell<TreeNode>>"));

    let search = generate("напиши бинарный поиск на rust").unwrap();
    assert_eq!(search.pattern_id, "binary_search");
    assert!(search.code.contains("Option<usize>"));

    let fib = generate("функция чисел фибоначчи на rust").unwrap();
    assert_eq!(fib.pattern_id, "fibonacci");
    assert!(fib.code.contains("fn fibonacci"));

    let stack = generate("реализуй стек на rust").unwrap();
    assert_eq!(stack.pattern_id, "stack");
    assert!(stack.code.contains("struct Stack"));
    assert!(stack.code.contains("fn pop"));
}

#[test]
fn generate_function_and_struct_fallbacks() {
    let add = generate("сделай функцию сложения на rust").unwrap();
    assert!(add.code.contains("fn add(a: i32, b: i32) -> i32"));
    assert!(add.code.contains("a + b"));

    let divide = generate("сделай функцию деления на rust").unwrap();
    assert!(divide.code.contains("Result<i32, String>"));
    assert!(divide.code.contains("Err("));

    let structure = generate("реализуй struct Account на rust").unwrap();
    assert!(structure.code.contains("struct Account"));
    assert!(structure.code.contains("impl Account"));
}

#[test]
fn generate_unknown_returns_none() {
    assert!(generate("напиши поэму про море").is_none());
    assert!(generate("расскажи шутку").is_none());
    assert!(generate("").is_none());
}

#[test]
fn explain_code_describes_constructs() {
    let explanation = explain_code(
        "fn add(a: i32, b: i32) -> i32 { let mut total = a + b; total }",
    );
    assert!(explanation.contains("fn —"), "unexpected: {explanation}");
    assert!(explanation.contains("изменяемой"), "unexpected: {explanation}");

    let matched = explain_code("match value { Some(v) => v, None => 0 }");
    assert!(matched.contains("match —"), "unexpected: {matched}");

    let async_expl = explain_code("#[tokio::main]\nasync fn main() { let text = fetch().await?; }");
    assert!(async_expl.contains("async fn"), "unexpected: {async_expl}");
    assert!(async_expl.contains("?"), "unexpected: {async_expl}");

    let empty = explain_code("просто текст без кода");
    assert!(empty.contains("Не вижу знакомых конструкций"), "unexpected: {empty}");
}

#[test]
fn scan_dangerous_flags_process_and_removal() {
    let findings = scan_dangerous("let out = Command::new(\"ls\").output();");
    assert_eq!(findings, vec!["Command::new".to_string()]);
    let findings = scan_dangerous("unsafe { std::fs::remove_file(\"x\") }");
    assert!(findings.contains(&"unsafe".to_string()));
    assert!(findings.contains(&"remove_file".to_string()));
    assert!(scan_dangerous("fn main() { println!(\"ok\"); }").is_empty());
}

#[test]
fn reply_generates_bubble_sort_and_calculator() {
    let mut model = fresh_model();
    let sort = model.reply("Напиши функцию сортировки пузырьком на Rust");
    assert!(sort.contains("bubble_sort"), "unexpected answer: {sort}");
    assert!(sort.contains("```rust"), "unexpected answer: {sort}");

    let mut model = fresh_model();
    let calc = model.reply("Сделай простой калькулятор CLI на Rust");
    assert!(calc.contains("stdin"), "unexpected answer: {calc}");
    assert!(calc.contains("f64"), "unexpected answer: {calc}");
}

#[test]
fn reply_explains_code_fragment() {
    let mut model = fresh_model();
    let answer = model.reply("что делает этот код: fn add(a: i32, b: i32) -> i32 { a + b }");
    assert!(answer.contains("fn —"), "unexpected answer: {answer}");
}

#[test]
fn gen_command_routes_and_fallback() {
    let mut model = fresh_model();
    let axum = model.gen_command("rust axum сервер");
    assert!(axum.contains("Router"), "unexpected: {axum}");
    let fallback = model.gen_command("rust напиши поэму");
    assert!(fallback.contains("Не нашла подходящий шаблон"), "unexpected: {fallback}");
}

#[test]
fn option_question_still_answered_from_intent() {
    let mut model = fresh_model();
    let answer = model.reply("Что такое Option?");
    assert!(
        answer.contains("Option") || answer.contains("unwrap"),
        "unexpected answer: {answer}"
    );
}

fn compile_and_run(code: &str, tag: &str, stdin_text: &str) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "whyed-neuro-{}-{}-{}",
        tag,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("main.rs");
    let exe = dir.join("program");
    std::fs::write(&source, code).unwrap();
    let compiled = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("rustc available");
    assert!(
        compiled.status.success(),
        "generated code does not compile: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let mut child = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_text.as_bytes());
    }
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    text
}

#[test]
fn generated_bubble_sort_compiles_and_runs() {
    let generated = generate("Напиши функцию сортировки пузырьком на Rust").unwrap();
    let out = compile_and_run(&generated.code, "bubble", "");
    assert!(out.contains("[1, 2, 3, 5, 8, 9]"), "unexpected run output: {out}");
}

#[test]
fn generated_calculator_compiles_and_runs() {
    let generated = generate("Сделай простой калькулятор CLI на Rust").unwrap();
    let out = compile_and_run(&generated.code, "calc", "2 + 3\n\n");
    assert!(out.contains("= 5"), "unexpected run output: {out}");
}

#[test]
fn all_generated_templates_pass_dangerous_scan() {
    for request in [
        "напиши axum сервер",
        "напиши игру змейка",
        "сделай калькулятор cli на rust",
        "напиши сортировку пузырьком на rust",
        "напиши парсер json на rust",
        "сделай http клиент на reqwest",
        "реализуй связный список на rust",
        "сделай бинарное дерево на rust",
        "напиши бинарный поиск на rust",
        "функция фибоначчи на rust",
        "реализуй стек на rust",
        "пример потоков на rust thread",
    ] {
        let generated = generate(request).unwrap_or_else(|| panic!("no pattern for {request}"));
        let findings = scan_dangerous(&generated.code);
        assert!(findings.is_empty(), "{request} flagged: {findings:?}");
    }
}
