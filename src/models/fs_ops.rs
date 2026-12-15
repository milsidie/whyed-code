use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MAX_READ_CHARS: usize = 20_000;

pub struct ProjectFs {
    root: PathBuf,
}

impl ProjectFs {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        let canonical = fs::canonicalize(&root)
            .map_err(|e| format!("Не могу открыть папку проекта {}: {}", root.display(), e))?;
        if !canonical.is_dir() {
            return Err(format!("{} — это не папка.", canonical.display()));
        }
        Ok(Self { root: canonical })
    }

    pub fn from_current_dir() -> Self {
        let root = std::env::var_os("WHYED_PROJECT_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            });
        match Self::new(root.clone()) {
            Ok(fs) => fs,
            Err(_) => {
                let fallback = PathBuf::from(".");
                Self::new(fallback).unwrap_or_else(|_| Self {
                    root: PathBuf::from("."),
                })
            }
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn resolve(&self, relative: &str) -> Result<PathBuf, String> {
        let relative = relative.trim();
        if relative.is_empty() {
            return Ok(self.root.clone());
        }
        let candidate = Path::new(relative);
        if candidate.is_absolute() {
            return Err(format!(
                "Путь «{}» выглядит абсолютным. В песочнице проекта я работаю только с путями внутри папки проекта.",
                relative
            ));
        }
        let mut joined = self.root.clone();
        for component in candidate.components() {
            match component {
                Component::Normal(part) => joined.push(part),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !joined.pop() || !joined.starts_with(&self.root) {
                        return Err(format!(
                            "Путь «{}» выходит за пределы папки проекта — это запрещено.",
                            relative
                        ));
                    }
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "Путь «{}» выходит за пределы папки проекта — это запрещено.",
                        relative
                    ));
                }
            }
        }
        if !joined.starts_with(&self.root) {
            return Err(format!(
                "Путь «{}» выходит за пределы папки проекта — это запрещено.",
                relative
            ));
        }
        Ok(joined)
    }

    fn resolve_existing_parent(&self, relative: &str) -> Result<PathBuf, String> {
        let joined = self.resolve(relative)?;
        let mut ancestor = joined.clone();
        while !ancestor.exists() {
            if !ancestor.pop() {
                break;
            }
        }
        let canonical = fs::canonicalize(&ancestor)
            .map_err(|e| format!("Не могу проверить путь {}: {}", ancestor.display(), e))?;
        if !canonical.starts_with(&self.root) {
            return Err(format!(
                "Путь «{}» выходит за пределы папки проекта — это запрещено.",
                relative
            ));
        }
        Ok(joined)
    }

    fn relative_display(&self, path: &Path) -> String {
        match path.strip_prefix(&self.root) {
            Ok(rel) if !rel.as_os_str().is_empty() => {
                rel.to_string_lossy().replace('\\', "/")
            }
            _ => ".".to_string(),
        }
    }

    pub fn list_dir(&self, relative: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if !path.exists() {
            return Err(format!("Папки «{}» не существует.", relative));
        }
        if !path.is_dir() {
            return Err(format!("«{}» — это файл, а не папка.", relative));
        }
        eprintln!("[fs] list {}", self.relative_display(&path));
        let mut entries: Vec<String> = Vec::new();
        let read_dir = fs::read_dir(&path)
            .map_err(|e| format!("Не могу прочитать папку {}: {}", path.display(), e))?;
        for entry in read_dir {
            let entry = entry.map_err(|e| format!("Ошибка чтения папки: {}", e))?;
            let name = entry.file_name().to_string_lossy().to_string();
            let entry_path = entry.path();
            let suffix = if entry_path.is_dir() { "/" } else { "" };
            entries.push(format!("{}{}", name, suffix));
        }
        entries.sort();
        if entries.is_empty() {
            return Ok(format!("В папке {} пока пусто.", self.relative_display(&path)));
        }
        Ok(format!(
            "В папке {}:\n{}",
            self.relative_display(&path),
            entries
                .iter()
                .map(|name| format!("• {}", name))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    pub fn read_file(&self, relative: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if !path.exists() {
            return Err(format!("Файла «{}» не существует.", relative));
        }
        if path.is_dir() {
            return Err(format!("«{}» — это папка, а не файл.", relative));
        }
        eprintln!("[fs] read {}", self.relative_display(&path));
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Не могу прочитать {}: {}", relative, e))?;
        let total = text.chars().count();
        if total > MAX_READ_CHARS {
            let cut: String = text.chars().take(MAX_READ_CHARS).collect();
            Ok(format!(
                "{}\n…(файл длинный: показано первые {} из {} символов)",
                cut, MAX_READ_CHARS, total
            ))
        } else {
            Ok(text)
        }
    }

    pub fn create_file(&self, relative: &str, content: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if path.exists() {
            return Err(format!(
                "Файл «{}» уже существует. Чтобы изменить его, попроси меня записать файл целиком или изменить строку.",
                relative
            ));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не могу создать папку для {}: {}", relative, e))?;
        }
        eprintln!(
            "[fs] create {} ({} символов)",
            self.relative_display(&path),
            content.chars().count()
        );
        fs::write(&path, content)
            .map_err(|e| format!("Не могу создать {}: {}", relative, e))?;
        Ok(format!(
            "Создала файл {} ({} символов).",
            self.relative_display(&path),
            content.chars().count()
        ))
    }

    pub fn write_file(&self, relative: &str, content: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if path.exists() && path.is_dir() {
            return Err(format!("«{}» — это папка, а не файл.", relative));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не могу создать папку для {}: {}", relative, e))?;
        }
        eprintln!(
            "[fs] write {} ({} символов)",
            self.relative_display(&path),
            content.chars().count()
        );
        fs::write(&path, content)
            .map_err(|e| format!("Не могу записать {}: {}", relative, e))?;
        Ok(format!(
            "Записала файл {} ({} символов).",
            self.relative_display(&path),
            content.chars().count()
        ))
    }

    pub fn mkdir(&self, relative: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if path.exists() && path.is_dir() {
            return Ok(format!("Папка {} уже есть.", self.relative_display(&path)));
        }
        if path.exists() {
            return Err(format!("«{}» уже существует и это не папка.", relative));
        }
        eprintln!("[fs] mkdir {}", self.relative_display(&path));
        fs::create_dir_all(&path)
            .map_err(|e| format!("Не могу создать папку {}: {}", relative, e))?;
        Ok(format!("Создала папку {}.", self.relative_display(&path)))
    }

    pub fn edit_line(&self, relative: &str, line_number: usize, new_text: &str) -> Result<String, String> {
        if line_number == 0 {
            return Err("Номер строки начинается с 1.".to_string());
        }
        let path = self.resolve_existing_parent(relative)?;
        if !path.exists() || path.is_dir() {
            return Err(format!("Файла «{}» не существует.", relative));
        }
        eprintln!(
            "[fs] edit {}:{}",
            self.relative_display(&path),
            line_number
        );
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Не могу прочитать {}: {}", relative, e))?;
        let has_trailing_newline = text.ends_with('\n');
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        if line_number > lines.len() {
            return Err(format!(
                "В файле {} строк: {}, а ты просишь строку {}.",
                relative,
                lines.len(),
                line_number
            ));
        }
        let old = lines[line_number - 1].clone();
        lines[line_number - 1] = new_text.to_string();
        let mut joined = lines.join("\n");
        if has_trailing_newline {
            joined.push('\n');
        }
        fs::write(&path, joined)
            .map_err(|e| format!("Не могу изменить {}: {}", relative, e))?;
        Ok(format!(
            "В файле {} заменила строку {}: было «{}», стало «{}».",
            self.relative_display(&path),
            line_number,
            old,
            new_text
        ))
    }

    pub fn rename_or_move(&self, from: &str, to: &str) -> Result<String, String> {
        let source = self.resolve_existing_parent(from)?;
        let target = self.resolve_existing_parent(to)?;
        if !source.exists() {
            return Err(format!("«{}» не существует.", from));
        }
        if target.exists() {
            return Err(format!(
                "«{}» уже существует — не буду ничего перезаписывать без твоего ведома.",
                to
            ));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не могу создать папку для {}: {}", to, e))?;
        }
        eprintln!(
            "[fs] mv {} -> {}",
            self.relative_display(&source),
            self.relative_display(&target)
        );
        fs::rename(&source, &target)
            .map_err(|e| format!("Не могу переместить {} в {}: {}", from, to, e))?;
        Ok(format!(
            "Переместила {} в {}.",
            self.relative_display(&source),
            self.relative_display(&target)
        ))
    }

    pub fn remove_file(&self, relative: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if !path.exists() {
            return Err(format!("Файла «{}» не существует.", relative));
        }
        if path.is_dir() {
            return Err(format!(
                "«{}» — это папка. Для неё нужна отдельная команда удаления папки.",
                relative
            ));
        }
        eprintln!("[fs] rm {}", self.relative_display(&path));
        fs::remove_file(&path)
            .map_err(|e| format!("Не могу удалить {}: {}", relative, e))?;
        Ok(format!("Удалила файл {}.", self.relative_display(&path)))
    }

    pub fn remove_dir(&self, relative: &str) -> Result<String, String> {
        let path = self.resolve_existing_parent(relative)?;
        if path == self.root {
            return Err("Корень проекта удалять нельзя.".to_string());
        }
        if !path.exists() {
            return Err(format!("Папки «{}» не существует.", relative));
        }
        if !path.is_dir() {
            return Err(format!("«{}» — это файл, а не папка.", relative));
        }
        eprintln!("[fs] rmdir {}", self.relative_display(&path));
        fs::remove_dir_all(&path)
            .map_err(|e| format!("Не могу удалить папку {}: {}", relative, e))?;
        Ok(format!("Удалила папку {}.", self.relative_display(&path)))
    }

    pub fn search_by_name(&self, needle: &str) -> Vec<String> {
        let needle_lower = needle.to_lowercase().replace('ё', "е");
        let mut found: Vec<String> = Vec::new();
        let mut stack: Vec<PathBuf> = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in read_dir.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.to_lowercase().replace('ё', "е").contains(&needle_lower) {
                    found.push(self.relative_display(&path));
                }
                if path.is_dir() && found.len() < 50 {
                    let skip = matches!(
                        name.as_str(),
                        "target" | ".git" | "node_modules" | ".whyed"
                    );
                    if !skip {
                        stack.push(path);
                    }
                }
                if found.len() >= 50 {
                    break;
                }
            }
            if found.len() >= 50 {
                break;
            }
        }
        found.sort();
        found
    }
}
