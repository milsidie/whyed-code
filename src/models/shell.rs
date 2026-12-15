use std::process::Command;

use super::fs_ops::ProjectFs;
use super::system::{run_sys_command, validate_host, SysAction};

#[derive(Clone, Debug, PartialEq)]
pub enum SafeCommand {
    ListFiles(String),
    ReadFile(String),
    Echo(String),
    Grep { pattern: String, file: String },
    Pwd,
    Whoami,
    IpConfig,
    Ping(String),
    CurlFetch(String),
}

pub struct ParsedShell {
    pub command: SafeCommand,
    pub needs_confirmation: bool,
    pub description: String,
}

pub fn validate_url(value: &str) -> Result<String, String> {
    let url = value.trim();
    if url.is_empty() || url.len() > 2000 {
        return Err("Нужен URL целиком, например: curl https://example.com".to_string());
    }
    if url.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '&' | '|' | '$' | '`' | '<' | '>')) {
        return Err(format!("URL «{}» содержит недопустимые символы.", value));
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| "Я открываю только http:// и https:// адреса.".to_string())?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.starts_with('-') || authority.contains('@') {
        return Err(format!("Недопустимый адрес: «{}».", value));
    }
    Ok(url.to_string())
}

pub fn parse_shell_command(input: &str) -> Result<ParsedShell, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(shell_help());
    }
    let mut tokens = trimmed.split_whitespace();
    let first = tokens.next().unwrap_or("").to_lowercase();
    let rest_tokens: Vec<&str> = tokens.collect();
    let rest = rest_tokens.join(" ");
    match first.as_str() {
        "ls" | "dir" | "список" => {
            let path = rest_tokens.first().copied().unwrap_or(".");
            Ok(ParsedShell {
                command: SafeCommand::ListFiles(path.to_string()),
                needs_confirmation: false,
                description: format!("показать файлы в {}", path),
            })
        }
        "cat" | "type" | "show" => {
            let Some(file) = rest_tokens.first().copied() else {
                return Err("Укажи файл: cat <путь внутри проекта>.".to_string());
            };
            Ok(ParsedShell {
                command: SafeCommand::ReadFile(file.to_string()),
                needs_confirmation: false,
                description: format!("прочитать файл {}", file),
            })
        }
        "echo" => Ok(ParsedShell {
            command: SafeCommand::Echo(rest),
            needs_confirmation: false,
            description: "вывести текст".to_string(),
        }),
        "grep" => {
            if rest_tokens.len() < 2 {
                return Err("Нужно два аргумента: grep <текст> <файл>.".to_string());
            }
            Ok(ParsedShell {
                command: SafeCommand::Grep {
                    pattern: rest_tokens[0].to_string(),
                    file: rest_tokens[1].to_string(),
                },
                needs_confirmation: false,
                description: format!("найти «{}» в файле {}", rest_tokens[0], rest_tokens[1]),
            })
        }
        "pwd" => Ok(ParsedShell {
            command: SafeCommand::Pwd,
            needs_confirmation: false,
            description: "показать папку проекта".to_string(),
        }),
        "whoami" => Ok(ParsedShell {
            command: SafeCommand::Whoami,
            needs_confirmation: false,
            description: "показать текущего пользователя".to_string(),
        }),
        "ipconfig" => Ok(ParsedShell {
            command: SafeCommand::IpConfig,
            needs_confirmation: false,
            description: "показать сетевые адреса".to_string(),
        }),
        "ping" => {
            let host = rest_tokens
                .first()
                .map(|h| validate_host(h))
                .transpose()?
                .unwrap_or_else(|| "127.0.0.1".to_string());
            Ok(ParsedShell {
                command: SafeCommand::Ping(host.clone()),
                needs_confirmation: false,
                description: format!("пропинговать {}", host),
            })
        }
        "curl" | "wget" => {
            let Some(raw_url) = rest_tokens.first().copied() else {
                return Err("Укажи URL: curl https://example.com.".to_string());
            };
            let url = validate_url(raw_url)?;
            Ok(ParsedShell {
                command: SafeCommand::CurlFetch(url.clone()),
                needs_confirmation: true,
                description: format!("запросить {}", url),
            })
        }
        "bash" | "zsh" | "powershell" | "pwsh" | "cmd" => Err(
            "Произвольные shell-команды я не запускаю — это опасно. Я понимаю безопасные команды: ls, cat, echo, grep, pwd, whoami, ipconfig, ping и curl/wget только с подтверждением. Список: /shell ls."
                .to_string(),
        ),
        _ => Err(shell_help()),
    }
}

pub fn shell_help() -> String {
    "Безопасные shell-команды: /shell ls [папка] — файлы проекта; /shell cat <файл> — прочитать файл; /shell echo <текст>; /shell grep <текст> <файл> — найти строки; /shell pwd; /shell whoami; /shell ipconfig; /shell ping <хост>; /shell curl <url> — запросить страницу (только с подтверждением /yes). Произвольные команды из bash/powershell/cmd не выполняю.".to_string()
}

pub fn fetch_url(url: &str) -> Result<String, String> {
    let url = validate_url(url)?;
    eprintln!("[shell] curl {}", url);
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Whyed-Code/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Не могу подготовить сетевой запрос: {}", e))?;
    let response = client
        .get(&url)
        .send()
        .map_err(|e| format!("Не удалось запросить {}: {}", url, e))?;
    let status = response.status();
    let text = response
        .text()
        .map_err(|e| format!("Не могу прочитать ответ {}: {}", url, e))?;
    if !status.is_success() {
        return Err(format!("Сервер ответил {} для {}.", status, url));
    }
    const MAX_CHARS: usize = 8_000;
    let total = text.chars().count();
    if total > MAX_CHARS {
        let cut: String = text.chars().take(MAX_CHARS).collect();
        Ok(format!(
            "{}\n…(ответ длинный: показано первые {} из {} символов)",
            cut, MAX_CHARS, total
        ))
    } else {
        Ok(text)
    }
}

pub fn execute_shell(fs: &ProjectFs, parsed: &ParsedShell) -> Result<String, String> {
    match &parsed.command {
        SafeCommand::ListFiles(path) => fs.list_dir(path),
        SafeCommand::ReadFile(path) => fs.read_file(path),
        SafeCommand::Echo(text) => Ok(text.clone()),
        SafeCommand::Grep { pattern, file } => {
            let content = fs.read_file(file)?;
            let needle = pattern.to_lowercase();
            let mut hits: Vec<String> = Vec::new();
            for (index, line) in content.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    hits.push(format!("{}:{}: {}", file, index + 1, line));
                    if hits.len() >= 50 {
                        break;
                    }
                }
            }
            if hits.is_empty() {
                Ok(format!("В файле {} ничего не нашла по запросу «{}».", file, pattern))
            } else {
                Ok(format!(
                    "Нашла в файле {} ({} совпадений):\n{}",
                    file,
                    hits.len(),
                    hits.join("\n")
                ))
            }
        }
        SafeCommand::Pwd => Ok(format!(
            "Папка проекта: {}",
            fs.root().to_string_lossy()
        )),
        SafeCommand::Whoami => {
            let output = Command::new("whoami")
                .output()
                .map_err(|e| format!("Не удалось выполнить whoami: {}", e))?;
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if text.is_empty() {
                Err("Команда whoami ничего не вернула.".to_string())
            } else {
                Ok(text)
            }
        }
        SafeCommand::IpConfig => run_sys_command(&SysAction::IpConfig, fs.root()),
        SafeCommand::Ping(host) => run_sys_command(&SysAction::Ping(host.clone()), fs.root()),
        SafeCommand::CurlFetch(url) => fetch_url(url),
    }
}
