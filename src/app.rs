use std::path::PathBuf;

use rustyline::{error::ReadlineError, DefaultEditor};

use crate::models::small::SmallModel;
use crate::ui;

pub struct App {
    editor: DefaultEditor,
    project: String,
    model: SmallModel,
    history: Option<PathBuf>,
}

impl App {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut editor = DefaultEditor::new()?;
        let history = history_path();

        if let Some(path) = &history {
            let _ = editor.load_history(path);
        }

        Ok(Self {
            editor,
            project: project_name(),
            model: SmallModel::trained(),
            history,
        })
    }

    pub fn initialize(&self) {
        ui::clear();
        ui::banner();

        let greeting = match self.model.user_name() {
            Some(name) => format!(
                "Здравствуйте, {}! Я Whyed, ваша напарница по проекту «{}». Я помню вас с прошлых разговоров и очень рада новой встрече. Напишите мне что-нибудь, и мы продолжим. Список команд: /help.",
                name, self.project
            ),
            None => format!(
                "Здравствуйте! Я Whyed, ваша напарница по проекту «{}». Напишите мне что-нибудь, и мы начнём. Список команд: /help.",
                self.project
            ),
        };
        ui::system_message(&greeting);
    }

    fn save_history(&mut self) {
        if let Some(path) = &self.history {
            let _ = self.editor.save_history(path);
        }
    }

    pub fn run(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let result = self.dialog();
        self.save_history();
        result
    }

    fn dialog(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        loop {
            let prompt = format!("{}/ ❯ ", self.project);

            match self.editor.readline(&prompt) {
                Ok(line) => {
                    let input = line.trim();

                    if input.is_empty() {
                        continue;
                    }

                    let _ = self.editor.add_history_entry(input);

                    let mut parts = input.splitn(2, char::is_whitespace);
                    let command = parts.next().unwrap_or("");
                    let argument = parts.next().unwrap_or("").trim();
                    match command.to_lowercase().as_str() {
                        "/exit" | "/quit" | "/выход" => {
                            ui::system_message("До встречи! Буду ждать вас снова.");
                            break;
                        }
                        "/clear" | "/очистить" => {
                            self.model.reset_conversation();
                            self.initialize()
                        }
                        "/help" | "/помощь" => ui::system_message(
                            "Команды: /help — справка, /clear — очистить экран, /memory — показать, что я о вас помню, /forget — забыть всё о вас, /forget <факт> — забыть один факт, /wiki <запрос> — поискать в Википедии и пересказать с нужной подробностью и стилем, /search <запрос> — поискать в интернете через DuckDuckGo, /context — показать окно контекста, /хорошо — научить меня этой фразе после удачного ответа, /плохо — отметить неудачный ответ, /learn — что я выучила, /learn reset — сбросить выученное, /explain — как я пришла к последнему ответу по графу знаний, /graph — состояние графа знаний, /fs — файлы проекта в песочнице, /sys — системные команды Windows, /shell — безопасные shell-команды, /gen rust <запрос> — сгенерировать код на Rust по шаблону, /yes и /no — подтвердить или отменить опасное действие, /exit — выход. Всё остальное можно просто писать мне, как человеку.",
                        ),
                        "/хорошо" | "/good" | "/молодец" => {
                            let reply = self.model.rate_last(true);
                            ui::assistant_message(&reply);
                        }
                        "/плохо" | "/bad" => {
                            let reply = self.model.rate_last(false);
                            ui::assistant_message(&reply);
                        }
                        "/learn" | "/учиться" | "/обучение" => {
                            if argument == "reset" || argument == "сброс" {
                                let removed = self.model.reset_learning();
                                ui::assistant_message(&format!(
                                    "Сбросила все выученные примеры: {}",
                                    removed
                                ));
                            } else {
                                let report = self.model.learning_report();
                                ui::assistant_message(&report);
                            }
                        }
                        "/learning_reset" | "/сброс_обучения" => {
                            let removed = self.model.reset_learning();
                            ui::assistant_message(&format!(
                                "Сбросила все выученные примеры: {}",
                                removed
                            ));
                        }
                        "/memory" | "/память" => {
                            let report = self.model.memory_report();
                            ui::assistant_message(&report);
                        }
                        "/context" | "/контекст" => {
                            let report = self.model.context_report();
                            ui::assistant_message(&report);
                        }
                        "/explain" | "/объясни" => {
                            let report = self.model.explain_last();
                            ui::assistant_message(&report);
                        }
                        "/graph" | "/граф" => {
                            let report = self.model.graph_report();
                            ui::assistant_message(&report);
                        }
                        "/fs" | "/файлы" => {
                            let reply = self.model.fs_command(argument);
                            ui::assistant_message(&reply);
                        }
                        "/sys" | "/система" => {
                            let reply = self.model.sys_command(argument);
                            ui::assistant_message(&reply);
                        }
                        "/shell" | "/шелл" => {
                            let reply = self.model.shell_command(argument);
                            ui::assistant_message(&reply);
                        }
                        "/gen" | "/код" => {
                            let reply = self.model.gen_command(argument);
                            ui::assistant_message(&reply);
                        }
                        "/yes" | "/да" => {
                            let reply = self.model.confirm_pending();
                            ui::assistant_message(&reply);
                        }
                        "/no" | "/нет" => {
                            let reply = self.model.cancel_pending();
                            ui::assistant_message(&reply);
                        }
                        "/search" | "/поиск" => {
                            let reply = self.model.web_search(argument);
                            ui::assistant_message(&reply);
                        }
                        "/wiki" | "/вики" => {
                            let reply = self.model.wiki_search(argument);
                            ui::assistant_message(&reply);
                        }
                        "/forget" | "/забудь" => {
                            let reply = if argument.is_empty() {
                                self.model.forget_all()
                            } else {
                                self.model.forget_one(argument)
                            };
                            ui::assistant_message(&reply);
                        }
                        _ => {
                            let reply = self.model.reply(input);
                            ui::assistant_message(&reply);
                        }
                    }
                }

                Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => {
                    ui::system_message("До встречи! Буду ждать вас снова.");
                    break;
                }

                Err(error) => {
                    ui::system_error(&error.to_string());
                    return Err(Box::new(error));
                }
            }
        }

        Ok(())
    }
}

fn history_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".whyed_history"))
}

fn project_name() -> String {
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string())
}
