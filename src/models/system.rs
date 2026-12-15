use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
#[cfg(windows)]
use std::process::Stdio;

pub const MAX_OUTPUT_CHARS: usize = 12_000;

#[derive(Clone, Debug, PartialEq)]
pub enum SysAction {
    Info,
    Processes,
    KillProcess(String),
    StartApp(String),
    Ping(String),
    IpConfig,
    FlushDns,
    Tracert(String),
    Shutdown,
    Reboot,
    Sleep,
    ClipboardGet,
    ClipboardSet(String),
    ClipboardClear,
    TempClean,
    Services(String),
    RegistryRead(String),
    Battery,
    SearchFiles(String),
}

pub fn action_name(action: &SysAction) -> &'static str {
    match action {
        SysAction::Info => "info",
        SysAction::Processes => "processes",
        SysAction::KillProcess(_) => "kill_process",
        SysAction::StartApp(_) => "start_app",
        SysAction::Ping(_) => "ping",
        SysAction::IpConfig => "ipconfig",
        SysAction::FlushDns => "flushdns",
        SysAction::Tracert(_) => "tracert",
        SysAction::Shutdown => "shutdown",
        SysAction::Reboot => "reboot",
        SysAction::Sleep => "sleep",
        SysAction::ClipboardGet => "clipboard_get",
        SysAction::ClipboardSet(_) => "clipboard_set",
        SysAction::ClipboardClear => "clipboard_clear",
        SysAction::TempClean => "temp_clean",
        SysAction::Services(_) => "services",
        SysAction::RegistryRead(_) => "registry_read",
        SysAction::Battery => "battery",
        SysAction::SearchFiles(_) => "search_files",
    }
}

pub fn requires_confirmation(action: &SysAction) -> bool {
    matches!(
        action,
        SysAction::KillProcess(_)
            | SysAction::Shutdown
            | SysAction::Reboot
            | SysAction::Sleep
            | SysAction::ClipboardClear
            | SysAction::TempClean
    )
}

pub fn describe_action(action: &SysAction) -> String {
    match action {
        SysAction::Info => "показать информацию о системе".to_string(),
        SysAction::Processes => "показать список процессов".to_string(),
        SysAction::KillProcess(target) => format!("завершить процесс {}", target),
        SysAction::StartApp(app) => format!("запустить {}", app),
        SysAction::Ping(host) => format!("пропинговать {}", host),
        SysAction::IpConfig => "показать сетевые адреса".to_string(),
        SysAction::FlushDns => "очистить кэш DNS".to_string(),
        SysAction::Tracert(host) => format!("трассировать маршрут до {}", host),
        SysAction::Shutdown => "выключить компьютер через 30 секунд".to_string(),
        SysAction::Reboot => "перезагрузить компьютер через 30 секунд".to_string(),
        SysAction::Sleep => "перевести компьютер в спящий режим".to_string(),
        SysAction::ClipboardGet => "прочитать буфер обмена".to_string(),
        SysAction::ClipboardSet(_) => "записать текст в буфер обмена".to_string(),
        SysAction::ClipboardClear => "очистить буфер обмена".to_string(),
        SysAction::TempClean => "удалить временные файлы пользователя".to_string(),
        SysAction::Services(name) if name.is_empty() => "показать службы".to_string(),
        SysAction::Services(name) => format!("проверить службу {}", name),
        SysAction::RegistryRead(path) => format!("прочитать ветку реестра {}", path),
        SysAction::Battery => "показать схему питания".to_string(),
        SysAction::SearchFiles(mask) => format!("найти файлы по маске {}", mask),
    }
}

pub fn validate_host(value: &str) -> Result<String, String> {
    let host = value.trim();
    if host.is_empty() || host.len() > 253 {
        return Err("Нужен адрес хоста, например: 8.8.8.8 или example.com.".to_string());
    }
    if host.starts_with('-') {
        return Err("Хост не может начинаться с дефиса.".to_string());
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(format!(
            "Хост «{}» содержит недопустимые символы. Я работаю только с чистыми адресами без пробелов и специальных символов.",
            value
        ));
    }
    Ok(host.to_string())
}

pub fn validate_pid(value: &str) -> Result<String, String> {
    let pid: u32 = value
        .trim()
        .parse()
        .map_err(|_| format!("«{}» — не номер процесса. Укажи PID числом, например: 1234.", value))?;
    if pid < 10 {
        return Err("PID меньше 10 — это системные процессы, их завершать нельзя.".to_string());
    }
    Ok(pid.to_string())
}

pub fn validate_process_name(value: &str) -> Result<String, String> {
    let name = value.trim();
    if name.is_empty() || name.len() > 64 {
        return Err("Нужное имя процесса, например: notepad.".to_string());
    }
    if name.starts_with('-') {
        return Err("Имя процесса не может начинаться с дефиса.".to_string());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!(
            "Имя процесса «{}» содержит недопустимые символы.",
            value
        ));
    }
    Ok(name.to_string())
}

pub fn validate_service_name(value: &str) -> Result<String, String> {
    let name = value.trim();
    if name.is_empty() {
        return Ok(String::new());
    }
    if name.len() > 128
        || name.starts_with('-')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("Недопустимое имя службы: «{}».", value));
    }
    Ok(name.to_string())
}

pub fn validate_registry_path(value: &str) -> Result<String, String> {
    let path = value.trim();
    let normalized = path
        .replace("HKEY_CURRENT_USER", "HKCU")
        .replace("HKEY_LOCAL_MACHINE", "HKLM");
    if !(normalized.starts_with("HKCU\\") || normalized.starts_with("HKLM\\")) {
        return Err(
            "Читаю реестр только в ветках HKCU\\ и HKLM\\, например: HKCU\\Software\\Microsoft."
                .to_string(),
        );
    }
    if normalized.len() < 6
        || normalized.len() > 512
        || !normalized
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '\\' | '_' | '-' | '.'))
    {
        return Err(format!("Недопустимый путь реестра: «{}».", value));
    }
    Ok(normalized)
}

pub fn validate_search_mask(value: &str) -> Result<String, String> {
    let mask = value.trim();
    if mask.is_empty() || mask.len() > 120 {
        return Err("Нужна маска файла, например: *.rs или notes*.txt.".to_string());
    }
    if mask.starts_with('-')
        || mask.contains(['\\', '/', '"', '\'', ';', '&', '|', '$', '`', '\n', '\r'])
    {
        return Err(format!("Недопустимая маска поиска: «{}».", value));
    }
    Ok(mask.to_string())
}

fn validate_app(value: &str) -> Result<String, String> {
    let key = value.trim().to_lowercase().replace('ё', "е");
    let exe = match key.as_str() {
        "notepad" | "блокнот" => "notepad.exe",
        "calc" | "calculator" | "калькулятор" => "calc.exe",
        "taskmgr" | "taskmanager" | "диспетчер" => "taskmgr.exe",
        "mspaint" | "paint" => "mspaint.exe",
        "explorer" | "проводник" => "explorer.exe",
        "code" | "vscode" => "code.exe",
        "wt" | "terminal" | "терминал" => "wt.exe",
        _ => {
            return Err(format!(
                "Приложение «{}» не в белом списке. Разрешено запускать: notepad, calc, taskmgr, mspaint, explorer, code, wt.",
                value
            ))
        }
    };
    Ok(exe.to_string())
}

pub fn parse_sys_command(args: &str) -> Result<SysAction, String> {
    let trimmed = args.trim();
    if trimmed.is_empty() {
        return Err(sys_help());
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let verb_raw = parts.next().unwrap_or("").to_lowercase().replace('ё', "е");
    let rest = parts.next().unwrap_or("").trim();
    let first_arg = rest.split_whitespace().next().unwrap_or("");
    match verb_raw.as_str() {
        "info" | "инфо" | "система" | "сведения" => Ok(SysAction::Info),
        "processes" | "процессы" | "процесс" => Ok(SysAction::Processes),
        "kill" | "убить" | "заверши" | "завершить" | "останови" | "stop" => {
            if first_arg.is_empty() {
                return Err("Укажи процесс: /sys kill <PID или имя>, например: /sys kill 1234 или /sys kill notepad.".to_string());
            }
            if first_arg.chars().all(|c| c.is_ascii_digit()) {
                Ok(SysAction::KillProcess(validate_pid(first_arg)?))
            } else {
                Ok(SysAction::KillProcess(validate_process_name(first_arg)?))
            }
        }
        "start" | "запусти" | "запустить" | "открой" | "открыть" => {
            if first_arg.is_empty() {
                return Err("Укажи приложение из белого списка: /sys start notepad.".to_string());
            }
            Ok(SysAction::StartApp(validate_app(first_arg)?))
        }
        "ping" => {
            let host = if first_arg.is_empty() {
                "127.0.0.1".to_string()
            } else {
                validate_host(first_arg)?
            };
            Ok(SysAction::Ping(host))
        }
        "ipconfig" | "ip" => Ok(SysAction::IpConfig),
        "flushdns" | "dns" | "сбросdns" => Ok(SysAction::FlushDns),
        "tracert" => {
            let host = if first_arg.is_empty() {
                "8.8.8.8".to_string()
            } else {
                validate_host(first_arg)?
            };
            Ok(SysAction::Tracert(host))
        }
        "shutdown" | "выключи" | "выключить" | "выключение" => Ok(SysAction::Shutdown),
        "reboot" | "перезагрузи" | "перезагрузка" | "перезагрузить" => Ok(SysAction::Reboot),
        "sleep" | "сон" | "спящий" | "сна" => Ok(SysAction::Sleep),
        "clipboard" | "clip" | "буфер" => {
            let sub = first_arg.to_lowercase();
            match sub.as_str() {
                "get" | "покажи" | "прочитай" | "" => Ok(SysAction::ClipboardGet),
                "clear" | "очисти" | "очистить" => Ok(SysAction::ClipboardClear),
                "set" => {
                    let text = rest
                        .split_once(char::is_whitespace)
                        .map(|(_, tail)| tail.trim())
                        .unwrap_or("");
                    if text.is_empty() {
                        Err("Укажи текст для буфера обмена: /sys clip set Привет.".to_string())
                    } else {
                        Ok(SysAction::ClipboardSet(text.to_string()))
                    }
                }
                _ => Err("Для буфера обмена: /sys clip get | /sys clip set <текст> | /sys clip clear.".to_string()),
            }
        }
        "temp" | "temp-clean" | "очисти-temp" | "временные" => Ok(SysAction::TempClean),
        "services" | "службы" | "служба" => Ok(SysAction::Services(validate_service_name(first_arg)?)),
        "registry" | "реестр" => {
            if rest.is_empty() {
                Err("Укажи ветку реестра только для чтения: /sys registry HKCU\\Software\\Microsoft.".to_string())
            } else {
                Ok(SysAction::RegistryRead(validate_registry_path(rest)?))
            }
        }
        "battery" | "батарея" | "питание" => Ok(SysAction::Battery),
        "search" | "найди" | "поиск" => {
            if rest.is_empty() {
                Err("Укажи маску файла: /sys search *.rs.".to_string())
            } else {
                Ok(SysAction::SearchFiles(validate_search_mask(rest)?))
            }
        }
        _ => Err(sys_help()),
    }
}

pub fn sys_help() -> String {
    "Системные команды (белый список): /sys info — сведения о системе; /sys processes — процессы; /sys kill <PID|имя> — завершить (с подтверждением); /sys start <notepad|calc|taskmgr|explorer|code|wt> — запустить; /sys ping <хост>; /sys ipconfig; /sys flushdns; /sys tracert <хост>; /sys services [имя]; /sys registry <HKCU\\...|HKLM\\...> — только чтение; /sys battery; /sys clip get|set <текст>|clear; /sys search <маска> — файлы в проекте; /sys temp — очистить временные файлы (с подтверждением); /sys shutdown|reboot|sleep — с подтверждением. Произвольные команды не выполняю.".to_string()
}

pub fn natural_sys_action(joined: &str) -> Option<SysAction> {
    let text = joined;
    if text.contains("диспетчер задач") {
        return Some(SysAction::StartApp("taskmgr.exe".to_string()));
    }
    if text.contains("очисти буфер обмена") || text.contains("очистить буфер обмена") {
        return Some(SysAction::ClipboardClear);
    }
    if text.contains("покажи ip") || text.contains("мой ip") || text.contains("ip адрес") {
        return Some(SysAction::IpConfig);
    }
    if text.contains("очисти временные файлы") || text.contains("очистить временные файлы") {
        return Some(SysAction::TempClean);
    }
    if text.contains("перезагрузи компьютер") || text.contains("перезагрузка компьютера") {
        return Some(SysAction::Reboot);
    }
    if text.contains("выключи компьютер") || text.contains("выключить компьютер") {
        return Some(SysAction::Shutdown);
    }
    if text.contains("спящий режим") || text.contains("режим сна") {
        return Some(SysAction::Sleep);
    }
    if text.contains("список процессов") || text.contains("покажи процессы") {
        return Some(SysAction::Processes);
    }
    if text.contains("покажи буфер обмена") || text.contains("прочитай буфер обмена") {
        return Some(SysAction::ClipboardGet);
    }
    if text.contains("статус служб") || text.contains("список служб") {
        return Some(SysAction::Services(String::new()));
    }
    if text.contains("информацию о системе") || text.contains("информация о системе") {
        return Some(SysAction::Info);
    }
    if text.contains("блокнот") && (text.contains("открой") || text.contains("запусти")) {
        return Some(SysAction::StartApp("notepad.exe".to_string()));
    }
    if text.contains("проводник") && (text.contains("открой") || text.contains("запусти")) {
        return Some(SysAction::StartApp("explorer.exe".to_string()));
    }
    if text.contains("калькулятор") && (text.contains("открой") || text.contains("запусти")) {
        return Some(SysAction::StartApp("calc.exe".to_string()));
    }
    for verb in ["заверши процесс", "убий процесс", "останови процесс", "завершить процесс"] {
        if let Some(rest) = text.split(verb).nth(1) {
            let target = rest.split_whitespace().next().unwrap_or("");
            if target.is_empty() {
                return None;
            }
            if target.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(pid) = validate_pid(target) {
                    return Some(SysAction::KillProcess(pid));
                }
            } else if let Ok(name) = validate_process_name(target) {
                return Some(SysAction::KillProcess(name));
            }
            return None;
        }
    }
    None
}

fn sys_log_path() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("WHYED_SYS_LOG_PATH") {
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".whyed_sys_log.jsonl"))
}

pub fn log_sys_action(action: &SysAction, detail: &str, ok: bool) {
    let Some(path) = sys_log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let entry = serde_json::json!({
        "ts": crate::models::learning::now_unix(),
        "action": action_name(action),
        "detail": detail.chars().take(300).collect::<String>(),
        "ok": ok,
    });
    let Ok(mut line) = serde_json::to_string(&entry) else {
        return;
    };
    line.push('\n');
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map(|mut handle| {
            let _ = handle.write_all(line.as_bytes());
        });
}

#[cfg(windows)]
fn decode_windows_output(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let mut out = String::new();
    for &byte in bytes {
        let ch = match byte {
            0x80..=0x9F => char::from_u32(0x0410 + u32::from(byte - 0x80)).unwrap_or('?'),
            0xA0..=0xAF => char::from_u32(0x0430 + u32::from(byte - 0xA0)).unwrap_or('?'),
            0xE0..=0xEF => char::from_u32(0x0440 + u32::from(byte - 0xE0)).unwrap_or('?'),
            0xF0 => 'Ё',
            0xF1 => 'ё',
            0x00..=0x7F => byte as char,
            _ => '?',
        };
        out.push(ch);
    }
    out
}

#[cfg(windows)]
fn truncate_output(text: &str) -> String {
    let total = text.chars().count();
    if total > MAX_OUTPUT_CHARS {
        let cut: String = text.chars().take(MAX_OUTPUT_CHARS).collect();
        format!(
            "{}\n…(вывод длинный: показано первые {} из {} символов)",
            cut, MAX_OUTPUT_CHARS, total
        )
    } else {
        text.to_string()
    }
}

#[cfg(windows)]
fn run_output(mut command: Command, action: &SysAction) -> Result<String, String> {
    eprintln!("[sys] {}", describe_action(action));
    let output = command
        .output()
        .map_err(|e| format!("Не удалось выполнить команду: {}", e))?;
    let stdout = decode_windows_output(&output.stdout);
    let stderr = decode_windows_output(&output.stderr);
    let combined = if stderr.trim().is_empty() {
        stdout
    } else if stdout.trim().is_empty() {
        stderr
    } else {
        format!("{}\n{}", stdout.trim_end(), stderr.trim())
    };
    let ok = output.status.success();
    let first_line = combined.lines().next().unwrap_or("").to_string();
    log_sys_action(action, &first_line, ok);
    if ok {
        let trimmed = combined.trim().to_string();
        if trimmed.is_empty() {
            Ok("Команда выполнена, вывода нет.".to_string())
        } else {
            Ok(truncate_output(&trimmed))
        }
    } else {
        Err(format!(
            "Команда не выполнилась (код {:?}): {}",
            output.status.code(),
            truncate_output(combined.trim())
        ))
    }
}

#[cfg(windows)]
fn powershell(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-Command")
        .arg(script);
    command
}

#[cfg(windows)]
const ENC: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; ";

#[cfg(windows)]
fn ps_escape_path(path: &str) -> String {
    path.replace('\'', "''")
}

pub fn run_sys_command(action: &SysAction, project_root: &Path) -> Result<String, String> {
    #[cfg(not(windows))]
    {
        let _ = (action, project_root);
        Err("Системные команды Windows доступны только в Windows 11.".to_string())
    }
    #[cfg(windows)]
    {
        match action {
            SysAction::Info => {
                let script = format!(
                    "{}Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,TotalVisibleMemorySize | Format-List; Get-CimInstance Win32_Processor | Select-Object -First 1 Name | Format-List; Get-CimInstance Win32_VideoController | Select-Object -First 1 Name | Format-List; Get-CimInstance Win32_BIOS | Select-Object Manufacturer,SerialNumber | Format-List",
                    ENC
                );
                run_output(powershell(&script), action)
            }
            SysAction::Processes => {
                let script = format!(
                    "{}Get-Process | Sort-Object CPU -Descending | Select-Object -First 25 Id,ProcessName,CPU | Format-Table -AutoSize | Out-String -Width 200",
                    ENC
                );
                run_output(powershell(&script), action)
            }
            SysAction::KillProcess(target) => {
                let script = if target.chars().all(|c| c.is_ascii_digit()) {
                    format!("{}Stop-Process -Id {} -Force -ErrorAction Stop; 'Готово.'", ENC, target)
                } else {
                    format!(
                        "{}Stop-Process -Name '{}' -Force -ErrorAction Stop; 'Готово.'",
                        ENC, target
                    )
                };
                run_output(powershell(&script), action)
            }
            SysAction::StartApp(app) => {
                let script = format!("{}Start-Process '{}'; 'Готово.'", ENC, app);
                run_output(powershell(&script), action)
            }
            SysAction::Ping(host) => {
                let mut command = Command::new("ping");
                command.arg("-n").arg("4").arg(host);
                run_output(command, action)
            }
            SysAction::IpConfig => run_output(Command::new("ipconfig"), action),
            SysAction::FlushDns => {
                let mut command = Command::new("ipconfig");
                command.arg("/flushdns");
                run_output(command, action)
            }
            SysAction::Tracert(host) => {
                let mut command = Command::new("tracert");
                command.arg("-h").arg("12").arg(host);
                run_output(command, action)
            }
            SysAction::Shutdown => {
                let mut command = Command::new("shutdown");
                command.arg("/s").arg("/t").arg("30");
                run_output(command, action)
            }
            SysAction::Reboot => {
                let mut command = Command::new("shutdown");
                command.arg("/r").arg("/t").arg("30");
                run_output(command, action)
            }
            SysAction::Sleep => {
                let mut command = Command::new("rundll32");
                command.arg("powrprof.dll,SetSuspendState 0,1,0");
                run_output(command, action)
            }
            SysAction::ClipboardGet => {
                let script = format!("{}Get-Clipboard -Raw", ENC);
                run_output(powershell(&script), action)
            }
            SysAction::ClipboardSet(text) => {
                eprintln!("[sys] {}", describe_action(action));
                let mut child = powershell(&format!("{}[Console]::In.ReadToEnd() | Set-Clipboard; 'Готово.'", ENC))
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("Не удалось выполнить команду: {}", e))?;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let output = child
                    .wait_with_output()
                    .map_err(|e| format!("Не удалось выполнить команду: {}", e))?;
                let ok = output.status.success();
                log_sys_action(action, &format!("{} символов", text.chars().count()), ok);
                if ok {
                    Ok("Текст записан в буфер обмена.".to_string())
                } else {
                    Err(format!(
                        "Не удалось записать в буфер обмена: {}",
                        decode_windows_output(&output.stderr).trim()
                    ))
                }
            }
            SysAction::ClipboardClear => {
                let script = format!("{}Set-Clipboard -Value $null; 'Готово.'", ENC);
                run_output(powershell(&script), action)
            }
            SysAction::TempClean => {
                let script = format!(
                    "{}$t=$env:TEMP; Get-ChildItem -Path $t -Recurse -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue; 'Временные файлы очищены.'",
                    ENC
                );
                run_output(powershell(&script), action)
            }
            SysAction::Services(name) => {
                let script = if name.is_empty() {
                    format!(
                        "{}Get-Service | Sort-Object Status,Name | Select-Object -First 40 Name,Status | Format-Table -AutoSize | Out-String -Width 200",
                        ENC
                    )
                } else {
                    format!(
                        "{}Get-Service -Name '{}' -ErrorAction Stop | Format-List Name,Status,StartType",
                        ENC, name
                    )
                };
                run_output(powershell(&script), action)
            }
            SysAction::RegistryRead(path) => {
                let mut command = Command::new("reg");
                command.arg("query").arg(path);
                run_output(command, action)
            }
            SysAction::Battery => {
                let mut command = Command::new("powercfg");
                command.arg("/getactivescheme");
                run_output(command, action)
            }
            SysAction::SearchFiles(mask) => {
                let root_text = ps_escape_path(&project_root.to_string_lossy());
                let script = format!(
                    "{}Get-ChildItem -Path '{}' -Recurse -File -Filter '{}' -ErrorAction SilentlyContinue | Select-Object -First 50 -ExpandProperty FullName",
                    ENC, root_text, mask
                );
                run_output(powershell(&script), action)
            }
        }
    }
}
