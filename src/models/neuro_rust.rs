use super::rust_kb_loader::{keyword_info, pattern_by_id, type_info};

pub struct GeneratedCode {
    pub pattern_id: &'static str,
    pub title: String,
    pub code: String,
    pub explanation: String,
}

fn normalized(request: &str) -> String {
    request.to_lowercase().replace('ё', "е")
}

fn titled(id: &'static str) -> String {
    pattern_by_id(id)
        .map(|pattern| pattern.title.clone())
        .unwrap_or_else(|| id.to_string())
}

fn make(id: &'static str, code: &str, explanation: &str) -> GeneratedCode {
    GeneratedCode {
        pattern_id: id,
        title: titled(id),
        code: code.trim().to_string(),
        explanation: explanation.to_string(),
    }
}

const BUBBLE_SORT: &str = r##"
fn bubble_sort(values: &mut [i32]) {
    let n = values.len();
    if n < 2 {
        return;
    }
    for i in 0..n {
        for j in 0..n - i - 1 {
            if values[j] > values[j + 1] {
                values.swap(j, j + 1);
            }
        }
    }
}

fn main() {
    let mut numbers = vec![5, 2, 8, 1, 9, 3];
    bubble_sort(&mut numbers);
    println!("{:?}", numbers);
}
"##;

const GENERIC_SORT: &str = r##"
fn sort_numbers(values: &mut Vec<i32>) {
    values.sort();
}

fn main() {
    let mut numbers = vec![5, 2, 8, 1, 9, 3];
    sort_numbers(&mut numbers);
    println!("по возрастанию: {:?}", numbers);

    numbers.sort_by(|a, b| b.cmp(a));
    println!("по убыванию: {:?}", numbers);
}
"##;

const CALCULATOR: &str = r##"
use std::io::{self, Write};

fn main() {
    loop {
        print!("выражение вида 2 + 3, выход — пустая строка: ");
        let _ = io::stdout().flush();

        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 3 {
            println!("нужен формат: число оператор число");
            continue;
        }
        let a: f64 = match parts[0].parse() {
            Ok(value) => value,
            Err(_) => {
                println!("первое число не разобрала");
                continue;
            }
        };
        let b: f64 = match parts[2].parse() {
            Ok(value) => value,
            Err(_) => {
                println!("второе число не разобрала");
                continue;
            }
        };
        let result = match parts[1] {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => {
                if b == 0.0 {
                    println!("на ноль делить нельзя");
                    continue;
                }
                a / b
            }
            _ => {
                println!("оператор нужен один из + - * /");
                continue;
            }
        };
        println!("{} {} {} = {}", a, parts[1], b, result);
    }
}
"##;

const AXUM_SERVER: &str = r##"
use axum::{routing::get, Router};

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(index))
        .route("/health", get(health));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .expect("порт 3000 занят");
    axum::serve(listener, app)
        .await
        .expect("сервер упал");
}

async fn index() -> &'static str {
    "Привет из Whyed!"
}

async fn health() -> &'static str {
    "OK"
}
"##;

const SNAKE_GAME: &str = r##"
use crossterm::{
    cursor,
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    collections::VecDeque,
    io::{self, Write},
    time::{Duration, Instant},
};

struct Game {
    snake: VecDeque<(i32, i32)>,
    direction: (i32, i32),
    food: (i32, i32),
}

impl Game {
    fn new() -> Self {
        let mut snake = VecDeque::new();
        snake.push_back((10, 10));
        snake.push_back((9, 10));
        snake.push_back((8, 10));
        Self {
            snake,
            direction: (1, 0),
            food: (15, 10),
        }
    }

    fn step(&mut self) {
        let head = self.snake.front().copied().unwrap_or((10, 10));
        let next = (head.0 + self.direction.0, head.1 + self.direction.1);
        self.snake.push_front(next);
        if next == self.food {
            self.food = (5, 5);
        } else {
            self.snake.pop_back();
        }
    }

    fn turn(&mut self, dx: i32, dy: i32) {
        if self.direction.0 + dx != 0 || self.direction.1 + dy != 0 {
            self.direction = (dx, dy);
        }
    }
}

fn main() -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, cursor::Hide)?;

    let mut game = Game::new();
    let mut last_step = Instant::now();
    loop {
        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') => break,
                    KeyCode::Up => game.turn(0, -1),
                    KeyCode::Down => game.turn(0, 1),
                    KeyCode::Left => game.turn(-1, 0),
                    KeyCode::Right => game.turn(1, 0),
                    _ => {}
                }
            }
        }
        if last_step.elapsed() >= Duration::from_millis(150) {
            game.step();
            last_step = Instant::now();
        }
        write!(stdout, "\x1b[H\x1b[2J")?;
        for y in 0..20 {
            for x in 0..40 {
                let symbol = if game.snake.contains(&(x, y)) {
                    "#"
                } else if game.food == (x, y) {
                    "*"
                } else {
                    " "
                };
                write!(stdout, "{}", symbol)?;
            }
            write!(stdout, "\r\n")?;
        }
        stdout.flush()?;
    }

    execute!(stdout, LeaveAlternateScreen, cursor::Show)?;
    disable_raw_mode()?;
    Ok(())
}
"##;

const JSON_PARSER: &str = r##"
use serde::Deserialize;
use std::{error::Error, fs};

#[derive(Debug, Deserialize)]
struct User {
    name: String,
    age: u32,
}

fn main() -> Result<(), Box<dyn Error>> {
    let text = fs::read_to_string("user.json")?;
    let user: User = serde_json::from_str(&text)?;
    println!("{}: {}", user.name, user.age);
    Ok(())
}
"##;

const HTTP_CLIENT: &str = r##"
#[tokio::main]
async fn main() -> Result<(), reqwest::Error> {
    let text = reqwest::get("https://example.com")
        .await?
        .text()
        .await?;
    println!("{}", text);
    Ok(())
}
"##;

const THREADS: &str = r##"
use std::thread;

fn main() {
    let mut handles = Vec::new();
    for i in 0..3 {
        handles.push(thread::spawn(move || {
            println!("работает поток {}", i);
            i * 10
        }));
    }
    for handle in handles {
        let result = handle.join().expect("поток упал");
        println!("результат: {}", result);
    }
}
"##;

const LINKED_LIST: &str = r##"
struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

struct List {
    head: Option<Box<Node>>,
}

impl List {
    fn new() -> Self {
        Self { head: None }
    }

    fn push_front(&mut self, value: i32) {
        let old_head = self.head.take();
        self.head = Some(Box::new(Node {
            value,
            next: old_head,
        }));
    }
}

fn main() {
    let mut list = List::new();
    list.push_front(1);
    list.push_front(2);
    list.push_front(3);
    println!("голова списка: {}", list.head.as_ref().unwrap().value);
}
"##;

const BINARY_TREE: &str = r##"
use std::{cell::RefCell, rc::Rc};

struct TreeNode {
    value: i32,
    left: Option<Rc<RefCell<TreeNode>>>,
    right: Option<Rc<RefCell<TreeNode>>>,
}

fn insert(root: &Option<Rc<RefCell<TreeNode>>>, value: i32) {
    match root {
        None => {}
        Some(node) => {
            let mut node = node.borrow_mut();
            if value < node.value {
                if node.left.is_none() {
                    node.left = Some(Rc::new(RefCell::new(TreeNode {
                        value,
                        left: None,
                        right: None,
                    })));
                } else {
                    insert(&node.left.clone(), value);
                }
            } else if node.right.is_none() {
                node.right = Some(Rc::new(RefCell::new(TreeNode {
                    value,
                    left: None,
                    right: None,
                })));
            } else {
                insert(&node.right.clone(), value);
            }
        }
    }
}

fn contains(root: &Option<Rc<RefCell<TreeNode>>>, value: i32) -> bool {
    match root {
        None => false,
        Some(node) => {
            let node = node.borrow();
            if value == node.value {
                true
            } else if value < node.value {
                contains(&node.left, value)
            } else {
                contains(&node.right, value)
            }
        }
    }
}
"##;

const BINARY_SEARCH: &str = r##"
fn binary_search(values: &[i32], target: i32) -> Option<usize> {
    let mut low = 0usize;
    let mut high = values.len();
    while low < high {
        let mid = (low + high) / 2;
        if values[mid] == target {
            return Some(mid);
        } else if values[mid] < target {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    None
}

fn main() {
    let numbers = vec![1, 3, 5, 7, 9, 11];
    println!("{:?}", binary_search(&numbers, 7));
}
"##;

const FIBONACCI: &str = r##"
fn fibonacci(n: u32) -> u64 {
    let mut a: u64 = 0;
    let mut b: u64 = 1;
    for _ in 0..n {
        let next = a + b;
        a = b;
        b = next;
    }
    a
}

fn main() {
    for n in 0..10 {
        println!("fib({}) = {}", n, fibonacci(n));
    }
}
"##;

const FILE_READER: &str = r##"
use std::{error::Error, fs};

fn read_text(path: &str) -> Result<String, Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    Ok(text)
}

fn main() -> Result<(), Box<dyn Error>> {
    let text = read_text("notes.txt")?;
    println!("{}", text);
    Ok(())
}
"##;

const STACK: &str = r##"
struct Stack<T> {
    items: Vec<T>,
}

impl<T> Stack<T> {
    fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn push(&mut self, value: T) {
        self.items.push(value);
    }

    fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }
}

fn main() {
    let mut stack = Stack::new();
    stack.push(1);
    stack.push(2);
    println!("{:?}", stack.pop());
}
"##;

fn arithmetic_function(kind: &str) -> GeneratedCode {
    let (name, body, title) = match kind {
        "sub" => ("subtract", "a - b", "Вычитание"),
        "mul" => ("multiply", "a * b", "Умножение"),
        _ => ("add", "a + b", "Сложение"),
    };
    let code = format!(
        "fn {}(a: i32, b: i32) -> i32 {{\n    {}\n}}\n\nfn main() {{\n    println!(\"{{}}\", {}(2, 3));\n}}",
        name, body, name
    );
    GeneratedCode {
        pattern_id: "function",
        title: title.to_string(),
        code,
        explanation: "Параметры с типами после имени функции, а последнее выражение без точки с запятой возвращается вызывающему.".to_string(),
    }
}

fn struct_template(request: &str) -> GeneratedCode {
    let stop = [
        "Сделай", "Напиши", "Реализуй", "Создай", "Объясни", "Придумай", "Покажи",
    ];
    let mut name = "User".to_string();
    for token in request.split_whitespace() {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
        let starts_upper = word.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
        let ascii_name = !word.is_empty()
            && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && word.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false);
        if starts_upper && ascii_name && !stop.contains(&word) {
            name = word.to_string();
            break;
        }
    }
    let code = format!(
        "struct {} {{\n    name: String,\n    age: u32,\n}}\n\nimpl {} {{\n    fn new(name: String, age: u32) -> Self {{\n        Self {{ name, age }}\n    }}\n}}\n\nfn main() {{\n    let user = {}::new(\"Аня\".to_string(), 25);\n    println!(\"{{}}: {{}}\", user.name, user.age);\n}}",
        name, name, name
    );
    GeneratedCode {
        pattern_id: "struct",
        title: format!("Структура {}", name),
        code,
        explanation: "Поля с типами описывают данные, а impl добавляет конструктор new. Self внутри impl — это сам тип.".to_string(),
    }
}

pub fn generate(request: &str) -> Option<GeneratedCode> {
    let text = normalized(request);
    let has = |needle: &str| text.contains(needle);
    if has("axum") || (has("сервер") && (has("http") || has("веб") || has("web") || has("api"))) {
        return Some(make(
            "axum_server",
            AXUM_SERVER,
            "В Cargo.toml нужны axum и tokio с features = [\"macros\", \"rt-multi-thread\"]. Router собирает маршруты, async fn обрабатывает запросы без блокировки, а axum::serve запускает сервер на TcpListener.",
        ));
    }
    if has("змейк") || has("snake") {
        return Some(make(
            "snake_game",
            SNAKE_GAME,
            "В Cargo.toml нужен crossterm. Game хранит змейку очередью VecDeque, step двигает голову и убирает хвост, а главный loop опрашивает события и перерисовывает поле примерно 7 раз в секунду. Выход — клавиша q.",
        ));
    }
    if has("калькулятор") {
        return Some(make(
            "calculator_cli",
            CALCULATOR,
            "Строка читается из stdin, by parts разбирается в f64, а оператор выбирает ветку match. Деление на ноль обрабатывается отдельно, чтобы не падать.",
        ));
    }
    if has("пузырьк") || has("bubble") {
        return Some(make(
            "bubble_sort",
            BUBBLE_SORT,
            "Функция принимает &mut [i32] — изменяемый срез, поэтому сортирует прямо на месте и не копирует вектор. Внутренний цикл каждый проход уносит самое большое число в конец.",
        ));
    }
    if (has("бинарн") && has("дерев")) || has("binary tree") || has("дерево поиска") {
        return Some(make(
            "binary_tree",
            BINARY_TREE,
            "Несколько владельцев у узлов дают Rc, а изменяемый доступ сквозь него — RefCell. insert идёт вниз по дереву: меньшие значения налево, большие направо, contains ищет тем же путём.",
        ));
    }
    if has("бинарн") && has("поиск") {
        return Some(make(
            "binary_search",
            BINARY_SEARCH,
            "Работает только на отсортированных данных: середина сравнивается с целью, и диапазон сужается вдвое. Нет значения — возвращается None.",
        ));
    }
    if has("связный список") || has("linked list") {
        return Some(make(
            "linked_list",
            LINKED_LIST,
            "Каждый узел владеет следующим через Option<Box<Node>>: Box кладёт узел на кучу, а Option честно говорит, где конец списка. take() временно забирает голову, чтобы перестроить список без лишних копий.",
        ));
    }
    if has("фибоначч") {
        return Some(make(
            "fibonacci",
            FIBONACCI,
            "Пара a и b сдвигается каждый шаг: следующее число — сумма двух предыдущих. Это быстрее наивной рекурсии и без риска переполнения стека на больших n.",
        ));
    }
    if has("стек") && !has("стеклоподъемник") {
        return Some(make(
            "stack",
            STACK,
            "Стек поверх Vec: push кладёт наверх, pop забирает с верха и возвращает Option, потому что пустой стек отдавать нечего.",
        ));
    }
    if has("json") && (has("парсер") || has("распарс") || has("прочита") || has("serde")) {
        return Some(make(
            "json_parser",
            JSON_PARSER,
            "В Cargo.toml нужны serde с features = [\"derive\"] и serde_json. Структура с Derive описывает форму JSON, а from_str собирает её из текста; ошибки чтения и парсинга уезжают оператором ? наверх.",
        ));
    }
    if has("reqwest") || (has("http") && has("клиент")) {
        return Some(make(
            "http_client",
            HTTP_CLIENT,
            "В Cargo.toml нужен reqwest с features = [\"blocking\"] для обычной версии или обычный reqwest для async. Запрос уходит через await, а оператор ? пробрасывает сетевые ошибки вызывающему.",
        ));
    }
    if has("поток") || has("thread") || has("многопоточ") {
        return Some(make(
            "threads",
            THREADS,
            "spawn запускает поток и сразу возвращает JoinHandle. move в замыкании передаёт владение захваченными переменными в новый поток, а join дожидается результата.",
        ));
    }
    if has("std::fs") || has("чтение файла") || has("прочитай файл кодом") {
        return Some(make(
            "file_reader",
            FILE_READER,
            "fs::read_to_string возвращает Result: успешный текст в Ok, а ошибка чтения — в Err. Оператор ? в main с Result-возвратом аккуратно пробрасывает ошибку наружу вместо паники.",
        ));
    }
    if has("сортировк") || has("sort") {
        return Some(make(
            "sort",
            GENERIC_SORT,
            "Vec::sort сортирует по возрастанию прямо на месте, а sort_by с компаратором b.cmp(a) разворачивает порядок. Для строк и своих типов понадобится порядок по умолчанию или свой компаратор.",
        ));
    }
    if has("функци") {
        if has("вычита") || has("разност") {
            return Some(arithmetic_function("sub"));
        }
        if has("умнож") {
            return Some(arithmetic_function("mul"));
        }
        if has("делен") {
            return Some(GeneratedCode {
                pattern_id: "function",
                title: "Безопасное деление".to_string(),
                code: "fn divide(a: i32, b: i32) -> Result<i32, String> {\n    if b == 0 {\n        Err(\"на ноль делить нельзя\".to_string())\n    } else {\n        Ok(a / b)\n    }\n}\n\nfn main() {\n    println!(\"{:?}\", divide(10, 2));\n}".to_string(),
                explanation: "Деление на ноль превращается в Err, а вызывающий разбирает Result через match или оператор ?. Это честнее, чем паника.".to_string(),
            });
        }
        if has("сложен") || has("сумм") || has("add") {
            return Some(arithmetic_function("add"));
        }
        return Some(GeneratedCode {
            pattern_id: "function",
            title: "Каркас функции".to_string(),
            code: "fn my_function(a: i32, b: i32) -> i32 {\n    a + b\n}\n\nfn main() {\n    println!(\"{}\", my_function(2, 3));\n}".to_string(),
            explanation: "Имя функции, параметры с типами и возвращаемый тип после стрелки. Скажи точнее, что функция должна делать — соберу тело под задачу.".to_string(),
        });
    }
    if has("struct") || has("структур") {
        return Some(struct_template(request));
    }
    if has("enum") || has("перечислен") {
        return Some(make(
            "enum",
            "enum Status {\n    Online,\n    Offline,\n    Busy,\n}\n\nfn main() {\n    let status = Status::Online;\n    match status {\n        Status::Online => println!(\"в сети\"),\n        Status::Offline => println!(\"не в сети\"),\n        Status::Busy => println!(\"занят\"),\n    }\n}",
            "Enum перечисляет все возможные варианты типа. match обязан обработать каждый вариант, иначе компилятор не пропустит код.",
        ));
    }
    if has("trait") || has("трейт") {
        return Some(make(
            "trait",
            "trait Greeter {\n    fn greet(&self) -> String;\n}\n\nstruct Robot;\n\nimpl Greeter for Robot {\n    fn greet(&self) -> String {\n        \"Привет! Я робот.\".to_string()\n    }\n}\n\nfn main() {\n    let robot = Robot;\n    println!(\"{}\", robot.greet());\n}",
            "Trait описывает контракт: любой тип с impl Greeter обязуется дать метод greet. Вызов идёт как у обычного метода, через точку.",
        ));
    }
    if has("impl") && has("метод") {
        return Some(make(
            "impl",
            "struct Counter {\n    value: i32,\n}\n\nimpl Counter {\n    fn new() -> Self {\n        Self { value: 0 }\n    }\n\n    fn increment(&mut self) {\n        self.value += 1;\n    }\n}\n\nfn main() {\n    let mut counter = Counter::new();\n    counter.increment();\n    println!(\"{}\", counter.value);\n}",
            "impl добавляет методы типу: new создаёт значение, а методы с &mut self могут его менять.",
        ));
    }
    None
}

const DANGEROUS: &[&str] = &[
    "Command::new",
    "std::process",
    "fs::remove",
    "remove_file",
    "remove_dir",
    "unsafe",
    "process::exit",
];

pub fn scan_dangerous(code: &str) -> Vec<String> {
    DANGEROUS
        .iter()
        .filter(|needle| code.contains(**needle))
        .map(|needle| needle.to_string())
        .collect()
}

fn keyword_bullet(key: &str, label: &str, out: &mut Vec<String>) {
    if let Some(info) = keyword_info(key) {
        let text = format!("{} — {}", label, info.description);
        if !out.contains(&text) {
            out.push(text);
        }
    }
}

fn type_bullet(key: &str, label: &str, out: &mut Vec<String>) {
    if let Some(info) = type_info(key) {
        let text = format!("{} — {}", label, info.description);
        if !out.contains(&text) {
            out.push(text);
        }
    }
}

pub fn explain_code(input: &str) -> String {
    let mut bullets: Vec<String> = Vec::new();
    if input.contains("async fn") || input.contains("#[tokio::main]") {
        bullets.push("async fn — асинхронная функция: она не блокирует поток, а умеет ждать (.await) другие операции.".to_string());
    }
    if input.contains(".await") {
        bullets.push(".await — ожидание асинхронной операции здесь, внутри async fn. Пока ждём сеть, поток может делать другое.".to_string());
    }
    if input.contains("fn ") {
        keyword_bullet("fn", "fn", &mut bullets);
    }
    if input.contains("let mut") {
        bullets.push("let mut — переменная объявлена изменяемой: её значение можно переприсваивать.".to_string());
    } else if input.contains("let ") {
        keyword_bullet("let", "let", &mut bullets);
    }
    if input.contains("struct ") {
        keyword_bullet("struct", "struct", &mut bullets);
    }
    if input.contains("enum ") {
        keyword_bullet("enum", "enum", &mut bullets);
    }
    if input.contains("trait ") {
        keyword_bullet("trait", "trait", &mut bullets);
    }
    if input.contains("impl ") {
        keyword_bullet("impl", "impl", &mut bullets);
    }
    if input.contains("match ") || input.contains("match{") {
        keyword_bullet("match", "match", &mut bullets);
    }
    if input.contains("if let") {
        bullets.push("if let — короткая форма match для одного варианта, остальное просто пропускается.".to_string());
    } else if input.contains("if ") {
        keyword_bullet("if", "if", &mut bullets);
    }
    if input.contains("for ") {
        keyword_bullet("for", "for", &mut bullets);
    }
    if input.contains("while ") {
        keyword_bullet("while", "while", &mut bullets);
    }
    if input.contains("loop") {
        keyword_bullet("loop", "loop", &mut bullets);
    }
    if input.contains("return") {
        keyword_bullet("return", "return", &mut bullets);
    }
    if input.contains("&mut") {
        bullets.push("&mut — изменяемая ссылка: доступ на запись, но только одна такая ссылка одновременно.".to_string());
    } else if input.contains("&str") || input.contains("&self") {
        bullets.push("& — ссылка без передачи владения: данные смотрят, но хозяин остаётся прежний.".to_string());
    }
    if input.contains("Vec<") {
        type_bullet("Vec", "Vec<T>", &mut bullets);
    }
    if input.contains("String") {
        type_bullet("String", "String", &mut bullets);
    }
    if input.contains("Option<") {
        type_bullet("Option", "Option<T>", &mut bullets);
    }
    if input.contains("Result<") {
        type_bullet("Result", "Result<T, E>", &mut bullets);
    }
    if input.contains(")?") || input.contains("?;") || input.contains("?;") || input.contains("?\n") {
        bullets.push("? — оператор проброса ошибки: при Err функция сразу выходит с этой ошибкой, при Ok продолжает с внутренним значением.".to_string());
    }
    if input.contains(".unwrap()") {
        bullets.push("unwrap() — беру значение и верю, что всё хорошо. Если ошибался — программа упадёт. Компилятор это разрешает, но в боевом коде лучше match или ?. ".trim().to_string());
    }
    if bullets.is_empty() {
        "Не вижу знакомых конструкций Rust в этом фрагменте. Пришли код с функциями, переменными или типами — разберу по кусочкам.".to_string()
    } else {
        format!(
            "Разбираю по кусочкам:\n{}",
            bullets
                .iter()
                .map(|line| format!("• {}", line))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}
