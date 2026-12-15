#[derive(Clone, Copy)]
enum Tok {
    Num(f64),
    Op(char),
    Open,
    Close,
}
struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}
impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.pos).copied()
    }

    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;

        while let Some(Tok::Op(op)) = self.peek() {
            if op != '+' && op != '-' {
                break;
            }

            self.pos += 1;
            let right = self.term()?;

            if op == '+' {
                value += right;
            } else {
                value -= right;
            }
        }

        Some(value)
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;

        while let Some(Tok::Op(op)) = self.peek() {
            if op != '*' && op != '/' {
                break;
            }

            self.pos += 1;
            let right = self.factor()?;

            if op == '*' {
                value *= right;
            } else {
                if right == 0.0 {
                    return None;
                }
                value /= right;
            }
        }

        Some(value)
    }

    fn factor(&mut self) -> Option<f64> {
        let tok = self.peek()?;
        self.pos += 1;

        match tok {
            Tok::Num(number) => Some(number),
            Tok::Op('-') => Some(-self.factor()?),
            Tok::Op('+') => self.factor(),
            Tok::Open => {
                let value = self.expr()?;

                match self.peek() {
                    Some(Tok::Close) => {
                        self.pos += 1;
                        Some(value)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
fn tokenize(text: &str) -> Option<Vec<Tok>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        if c.is_ascii_digit() || c == '.' {
            let start = i;

            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }

            let piece: String = chars[start..i].iter().collect();
            out.push(Tok::Num(piece.parse().ok()?));
            continue;
        }

        match c {
            '+' | '-' | '*' | '/' => out.push(Tok::Op(c)),
            '(' => out.push(Tok::Open),
            ')' => out.push(Tok::Close),
            _ => return None,
        }

        i += 1;
    }

    Some(out)
}
fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        let text = format!("{:.6}", value);
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
fn replace_number_words(text: &str) -> String {
    const WORD_NUMBERS: &[(&str, i64)] = &[
        ("ноль", 0),
        ("один", 1),
        ("одна", 1),
        ("два", 2),
        ("две", 2),
        ("три", 3),
        ("четыре", 4),
        ("пять", 5),
        ("шесть", 6),
        ("семь", 7),
        ("восемь", 8),
        ("девять", 9),
        ("десять", 10),
        ("одиннадцать", 11),
        ("двенадцать", 12),
        ("тринадцать", 13),
        ("четырнадцать", 14),
        ("пятнадцать", 15),
        ("шестнадцать", 16),
        ("семнадцать", 17),
        ("восемнадцать", 18),
        ("девятнадцать", 19),
        ("двадцать", 20),
        ("тридцать", 30),
        ("сорок", 40),
        ("пятьдесят", 50),
        ("шестьдесят", 60),
        ("семьдесят", 70),
        ("восемьдесят", 80),
        ("девяносто", 90),
        ("сто", 100),
        ("двести", 200),
        ("триста", 300),
        ("четыреста", 400),
        ("пятьсот", 500),
        ("шестьсот", 600),
        ("семьсот", 700),
        ("восемьсот", 800),
        ("девятьсот", 900),
        ("тысяча", 1000),
        ("тысячи", 1000),
        ("тысяч", 1000),
        ("миллион", 1000000),
        ("миллиона", 1000000),
        ("миллионов", 1000000),
        ("zero", 0),
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
    ];
    #[derive(Clone)]
    enum Token {
        Word(String),
        Sep(char),
    }
    let mut tokens: Vec<Token> = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            if !word.is_empty() {
                tokens.push(Token::Word(std::mem::take(&mut word)));
            }
            tokens.push(Token::Sep(c));
        }
    }
    if !word.is_empty() {
        tokens.push(Token::Word(word));
    }
    let number_value = |value: &str| -> Option<i64> {
        WORD_NUMBERS
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, number)| *number)
    };
    let mut out = String::new();
    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut has_number = false;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Word(value) => {
                if let Some(number) = number_value(value) {
                    if number >= 1000 {
                        let base = if current == 0 { 1 } else { current };
                        total += base * number;
                        current = 0;
                    } else {
                        current += number;
                    }
                    has_number = true;
                } else {
                    if has_number {
                        out.push_str(&(total + current).to_string());
                        total = 0;
                        current = 0;
                        has_number = false;
                    }
                    out.push_str(value);
                }
            }
            Token::Sep(separator) => {
                let next_is_number = matches!(tokens.get(index + 1), Some(Token::Word(next)) if number_value(next).is_some());
                if *separator == ' ' && has_number && next_is_number {
                    continue;
                }
                if has_number {
                    out.push_str(&(total + current).to_string());
                    total = 0;
                    current = 0;
                    has_number = false;
                }
                out.push(*separator);
            }
        }
    }
    if has_number {
        out.push_str(&(total + current).to_string());
    }
    out
}
pub(super) fn evaluate(input: &str) -> Option<Result<String, ()>> {
    let prepared_raw = input
        .to_lowercase()
        .replace("умножить на", "*")
        .replace("умножить", "*")
        .replace("разделить на", "/")
        .replace("поделить на", "/")
        .replace("разделить", "/")
        .replace("плюс", "+")
        .replace("минус", "-")
        .replace('×', "*")
        .replace('÷', "/")
        .replace(',', ".");
    let prepared = replace_number_words(&prepared_raw);

    let mut best: Option<String> = None;
    let mut current = String::new();

    let mut segments = Vec::new();

    for c in prepared.chars() {
        if c.is_ascii_digit() || " .+-*/()".contains(c) {
            current.push(c);
        } else {
            segments.push(std::mem::take(&mut current));
        }
    }

    segments.push(current);

    for segment in segments {
        let trimmed = segment.trim().to_string();
        let digits = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
        let has_op = trimmed.chars().any(|c| "+-*/".contains(c));

        if digits == 0 || !has_op {
            continue;
        }

        let better = match &best {
            Some(old) => digits > old.chars().filter(|c| c.is_ascii_digit()).count(),
            None => true,
        };

        if better {
            best = Some(trimmed);
        }
    }

    let expression = best?;
    let toks = match tokenize(&expression) {
        Some(toks) => toks,
        None => return Some(Err(())),
    };

    let mut parser = Parser { toks, pos: 0 };

    match parser.expr() {
        Some(value) if parser.pos == parser.toks.len() && value.is_finite() => {
            Some(Ok(format_number(value)))
        }
        _ => Some(Err(())),
    }
}
