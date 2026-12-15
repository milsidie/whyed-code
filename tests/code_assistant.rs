use whyed_code::models::fs_ops::ProjectFs;
use whyed_code::models::memory::UserMemory;
use whyed_code::models::shell::{parse_shell_command, SafeCommand};
use whyed_code::models::small::SmallModel;
use whyed_code::models::system::{
    parse_sys_command, requires_confirmation, validate_host, validate_pid, validate_process_name,
    validate_registry_path, validate_search_mask, SysAction,
};

fn temp_root(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "whyed-code-assistant-{}-{}-{}",
        tag,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fresh_model_at(root: &std::path::Path) -> SmallModel {
    let mut model = SmallModel::trained_with_memory(UserMemory::default());
    model.set_search_enabled(false);
    model.set_project_root(root.to_path_buf()).unwrap();
    model
}

#[test]
fn fs_sandbox_rejects_escape() {
    let root = temp_root("escape");
    let fs = ProjectFs::new(root.clone()).unwrap();
    assert!(fs.resolve("../evil.txt").is_err());
    assert!(fs.resolve("../../Windows/win.ini").is_err());
    assert!(fs.resolve("a/../../evil.txt").is_err());
    assert!(fs.create_file("../evil.txt", "boom").is_err());
    assert!(!root.parent().unwrap().join("evil.txt").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn fs_sandbox_rejects_absolute_windows_path() {
    let root = temp_root("abs");
    let fs = ProjectFs::new(root.clone()).unwrap();
    assert!(fs.resolve("C:\\Windows\\win.ini").is_err());
    assert!(fs.resolve("\\Windows\\win.ini").is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fs_roundtrip_create_read_edit_rename_search() {
    let root = temp_root("roundtrip");
    let fs = ProjectFs::new(root.clone()).unwrap();
    fs.create_file("notes/a.txt", "первая строка\nвторая строка").unwrap();
    let read = fs.read_file("notes/a.txt").unwrap();
    assert!(read.contains("первая строка"));
    fs.edit_line("notes/a.txt", 2, "изменённая вторая").unwrap();
    let read = fs.read_file("notes/a.txt").unwrap();
    assert!(read.contains("изменённая вторая"));
    fs.rename_or_move("notes/a.txt", "notes/b.txt").unwrap();
    assert!(root.join("notes/b.txt").exists());
    let listing = fs.list_dir("notes").unwrap();
    assert!(listing.contains("b.txt"), "listing: {listing}");
    let found = fs.search_by_name("b.txt");
    assert_eq!(found, vec!["notes/b.txt"]);
    fs.remove_file("notes/b.txt").unwrap();
    assert!(!root.join("notes/b.txt").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fs_mkdir_and_remove_dir() {
    let root = temp_root("mkdir");
    let fs = ProjectFs::new(root.clone()).unwrap();
    fs.mkdir("deep/nested").unwrap();
    assert!(root.join("deep/nested").is_dir());
    fs.create_file("deep/nested/x.txt", "x").unwrap();
    fs.remove_dir("deep").unwrap();
    assert!(!root.join("deep").exists());
    assert!(fs.remove_dir(".").is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn shell_parse_safe_commands() {
    let ls = parse_shell_command("ls").unwrap();
    assert_eq!(ls.command, SafeCommand::ListFiles(".".to_string()));
    assert!(!ls.needs_confirmation);
    let cat = parse_shell_command("cat notes.txt").unwrap();
    assert_eq!(cat.command, SafeCommand::ReadFile("notes.txt".to_string()));
    let echo = parse_shell_command("echo привет мир").unwrap();
    assert_eq!(echo.command, SafeCommand::Echo("привет мир".to_string()));
    let grep = parse_shell_command("grep игла hay.txt").unwrap();
    assert_eq!(
        grep.command,
        SafeCommand::Grep {
            pattern: "игла".to_string(),
            file: "hay.txt".to_string()
        }
    );
    let ping = parse_shell_command("ping 8.8.8.8").unwrap();
    assert_eq!(ping.command, SafeCommand::Ping("8.8.8.8".to_string()));
    assert!(!ping.needs_confirmation);
}

#[test]
fn shell_curl_needs_confirmation_and_arbitrary_rejected() {
    let curl = parse_shell_command("curl https://example.com/page").unwrap();
    assert!(curl.needs_confirmation);
    assert_eq!(
        curl.command,
        SafeCommand::CurlFetch("https://example.com/page".to_string())
    );
    let wget = parse_shell_command("wget https://example.com").unwrap();
    assert!(wget.needs_confirmation);
    for bad in [
        "powershell -Command Remove-Item C:\\",
        "bash -c ls",
        "cmd /c dir",
        "ls; rm -rf /",
        "curl ftp://example.com",
        "curl https://user:pass@example.com",
    ] {
        assert!(parse_shell_command(bad).is_err(), "accepted: {bad}");
    }
}

#[test]
fn system_validation_rejects_injection() {
    assert!(validate_pid("1234").is_ok());
    assert!(validate_pid("4").is_err());
    assert!(validate_pid("abc").is_err());
    assert!(validate_pid("123;calc").is_err());
    assert_eq!(validate_process_name("notepad").unwrap(), "notepad");
    assert!(validate_process_name("a;calc").is_err());
    assert!(validate_process_name("-Force").is_err());
    assert!(validate_host("8.8.8.8").is_ok());
    assert!(validate_host("example.com").is_ok());
    assert!(validate_host("exa mple").is_err());
    assert!(validate_host("-n").is_err());
    assert_eq!(
        validate_registry_path("HKCU\\Software\\Microsoft").unwrap(),
        "HKCU\\Software\\Microsoft"
    );
    assert!(validate_registry_path("HKCU\\Software /delete").is_err());
    assert!(validate_registry_path("HKLM\\SYSTEM").is_ok());
    assert_eq!(validate_search_mask("*.rs").unwrap(), "*.rs");
    assert!(validate_search_mask("*.rs; rm").is_err());
}

#[test]
fn system_parse_whitelist_and_confirmation_flags() {
    assert_eq!(parse_sys_command("info").unwrap(), SysAction::Info);
    assert_eq!(parse_sys_command("ipconfig").unwrap(), SysAction::IpConfig);
    assert_eq!(
        parse_sys_command("start notepad").unwrap(),
        SysAction::StartApp("notepad.exe".to_string())
    );
    assert_eq!(
        parse_sys_command("start taskmgr").unwrap(),
        SysAction::StartApp("taskmgr.exe".to_string())
    );
    let kill = parse_sys_command("kill 4242").unwrap();
    assert_eq!(kill, SysAction::KillProcess("4242".to_string()));
    assert!(requires_confirmation(&kill));
    assert!(requires_confirmation(&SysAction::Shutdown));
    assert!(requires_confirmation(&SysAction::ClipboardClear));
    assert!(requires_confirmation(&SysAction::TempClean));
    assert!(!requires_confirmation(&SysAction::IpConfig));
    assert!(!requires_confirmation(&SysAction::Ping("8.8.8.8".to_string())));
    assert!(parse_sys_command("start evilcmd").is_err());
    assert!(parse_sys_command("ping a;b").is_err());
    assert!(parse_sys_command("kill").is_err());
    assert!(parse_sys_command("format C:").is_err());
}

#[test]
fn natural_fs_flow_with_confirmation() {
    let root = temp_root("natural");
    let mut model = fresh_model_at(&root);
    let created = model.reply("создай файл notes.txt");
    assert!(created.contains("Создала"), "unexpected: {created}");
    assert!(root.join("notes.txt").exists());
    model.fs_command("write notes.txt первая строка");
    let shown = model.reply("покажи файл notes.txt");
    assert!(shown.contains("первая строка"), "unexpected: {shown}");
    let ask = model.reply("удали файл notes.txt");
    assert!(ask.contains("Подтверди"), "unexpected: {ask}");
    assert!(root.join("notes.txt").exists(), "deleted without confirm");
    let done = model.confirm_pending();
    assert!(done.contains("Удалила"), "unexpected: {done}");
    assert!(!root.join("notes.txt").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn natural_fs_escape_rejected_and_cancel_works() {
    let root = temp_root("cancel");
    let mut model = fresh_model_at(&root);
    model.fs_command("create keep.txt");
    let escaped = model.reply("удали файл ../evil.txt");
    assert!(
        escaped.contains("выходит за пределы") || escaped.contains("запрещено"),
        "unexpected: {escaped}"
    );
    model.reply("удали файл keep.txt");
    let cancelled = model.cancel_pending();
    assert!(cancelled.contains("Отменила"), "unexpected: {cancelled}");
    assert!(root.join("keep.txt").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fs_slash_commands_and_shell_ls_grep() {
    let root = temp_root("slash");
    let mut model = fresh_model_at(&root);
    let written = model.fs_command("write code.rs fn main() { println!(\"hi\"); }");
    assert!(written.contains("Записала"), "unexpected: {written}");
    let read = model.fs_command("read code.rs");
    assert!(read.contains("println!"), "unexpected: {read}");
    let listing = model.shell_command("ls");
    assert!(listing.contains("code.rs"), "unexpected: {listing}");
    let grep = model.shell_command("grep println code.rs");
    assert!(grep.contains("code.rs:1"), "unexpected: {grep}");
    let echoed = model.shell_command("echo привет");
    assert_eq!(echoed, "привет");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sys_shutdown_asks_confirmation_without_executing() {
    let mut model = fresh_model_at(&temp_root("sysconfirm"));
    let answer = model.sys_command("shutdown");
    assert!(answer.contains("Подтверди"), "unexpected: {answer}");
    let cancelled = model.cancel_pending();
    assert!(cancelled.contains("Отменила"), "unexpected: {cancelled}");
}

#[cfg(windows)]
#[test]
fn sys_ipconfig_natural_runs() {
    let mut model = fresh_model_at(&temp_root("ipconfig"));
    let answer = model.reply("покажи IP адрес");
    assert!(answer.contains("IP"), "unexpected answer: {answer}");
}

#[test]
fn rust_code_intents_answer_with_code() {
    let mut model = fresh_model_at(&temp_root("rustcode"));
    let sort = model.reply("напиши функцию сортировки на rust");
    assert!(sort.contains("fn "), "unexpected answer: {sort}");
    assert!(sort.to_lowercase().contains("sort"), "unexpected: {sort}");
    let lifetime = model.reply("объясни lifetime простыми словами");
    assert!(
        lifetime.contains("'a") || lifetime.contains("наклейка"),
        "unexpected answer: {lifetime}"
    );
    let result = model.reply("чем отличается option от result");
    assert!(
        result.contains("Option") || result.contains("unwrap"),
        "unexpected answer: {result}"
    );
    let predicted = model.predicted_intent("напиши функцию сортировки на rust");
    assert_eq!(predicted.map(|(name, _)| name), Some("rust_sort"));
}

#[test]
fn shell_curl_slash_asks_confirmation() {
    let mut model = fresh_model_at(&temp_root("curlconfirm"));
    let answer = model.shell_command("curl https://example.com");
    assert!(answer.contains("Подтверди"), "unexpected: {answer}");
    let cancelled = model.cancel_pending();
    assert!(cancelled.contains("Отменила"), "unexpected: {cancelled}");
}
