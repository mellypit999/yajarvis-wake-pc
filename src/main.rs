#![forbid(unsafe_code)]
use jarvis_plugin_sdk::{Map, Plugin, Response, Value, json, process};
mod config;
mod phrase;
mod wol;

use config::{Config, Mac};
use std::{collections::BTreeMap, sync::Mutex, time::Duration};
use tokio::task::JoinHandle;

const TOOL: &str = "wake_pc_wol";

// YaJarvis runs the manifest's main directly. Both ZIPs have identical executable
// bytes. Unknown executable names are not allowed to start either mode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Primary,
    Trial,
}
impl Mode {
    fn from_exe(file: &std::path::Path) -> Result<Self, String> {
        match file.file_name().and_then(|s| s.to_str()) {
            Some("wake-pc") => Ok(Self::Primary),
            Some("wake-pc-test") => Ok(Self::Trial),
            _ => Err("Проверьте имя исполняемого файла WoL.".into()),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Primary => "wake-pc/udp",
            Self::Trial => "wake-pc-test/udp",
        }
    }
    fn select(self, text: &str, cfg: &Config) -> Option<Mac> {
        if !cfg.armed || text.len() > 1024 {
            return None;
        }
        match self {
            Self::Primary => phrase::resolve(text, &cfg.pcs, cfg.default),
            Self::Trial if phrase::normalize(text) == "контрольный запуск" => {
                Some(cfg.default)
            }
            Self::Trial => None,
        }
    }
}

struct State {
    config: Result<Config, String>,
    jobs: BTreeMap<Mac, JoinHandle<()>>,
}

impl State {
    fn new(map: &Map<String, Value>) -> Self {
        Self {
            config: Config::parse(map),
            jobs: BTreeMap::new(),
        }
    }
    fn cancel(&mut self) {
        for (_, job) in std::mem::take(&mut self.jobs) {
            job.abort();
        }
    }
    fn check(&self) -> String {
        match &self.config {
            Err(msg) => format!("{msg} Отправка заблокирована."),
            Ok(cfg) => format!(
                "Настройки верны. ПК в списке — {}. Пакетов — {}, интервал — {} с. {} {} Проверка пакеты не отправляет.",
                cfg.pcs.len(),
                cfg.burst,
                cfg.interval,
                if cfg.armed {
                    "Отправка разрешена."
                } else {
                    "Отправка выключена."
                },
                if wol::lan().is_none() {
                    "Подсеть не определена, доступен только общий адрес."
                } else {
                    "Подсеть определена."
                }
            ),
        }
    }

    fn dispatch(&mut self, mode: Mode, method: &str, params: &Value) -> Result<Value, String> {
        let mac = match method {
            "panel.action" if params["action"] == "check-settings" => {
                return Ok(json!({"message":self.check()}));
            }
            "panel.action" => return Err("Неизвестная кнопка.".into()),
            "command" => {
                let Ok(cfg) = &self.config else {
                    return Ok(Value::Null);
                };

                let Some(mac) = params.as_str().and_then(|s| mode.select(s, cfg)) else {
                    return Ok(Value::Null);
                };
                mac
            }
            "tool" if mode == Mode::Primary && params["name"] == TOOL => {
                let cfg = self
                    .config
                    .as_ref()
                    .map_err(|_| "Проверьте настройки включения компьютера.")?;
                if !cfg.armed {
                    return Err("Включение компьютера отключено.".into());
                }
                let args = params["arguments"]
                    .as_object()
                    .ok_or("Нужны параметры инструмента.")?;
                if args.keys().any(|k| k != "pc") {
                    return Err("Допускается только имя компьютера.".into());
                }
                match args.get("pc") {
                    None => cfg.default,
                    Some(Value::String(s)) if s.is_empty() => cfg.default,
                    Some(Value::String(s)) => config::name(s.trim())
                        .as_ref()
                        .and_then(|key| cfg.pcs.get(key))
                        .copied()
                        .ok_or("Компьютер с таким именем не найден.")?,
                    _ => return Err("Неверное имя компьютера.".into()),
                }
            }
            "tool" => return Err("Неизвестный инструмент.".into()),
            _ => return Ok(Value::Null),
        };
        let cfg = self.config.as_ref().map_err(|_| "Проверьте настройки.")?;
        let total = cfg.burst;
        let interval = Duration::from_secs(cfg.interval.into());
        let send = || {
            let tx =
                wol::Sender::new(mac, mode.label()).map_err(|_| "Не удалось открыть UDP-сокет.")?;
            if !tx.attempt(1, total) {
                return Err("Не удалось отправить пакет включения.".to_string());
            }
            Ok(move |i| {
                tx.attempt(i, total);
            })
        };
        match schedule(&mut self.jobs, mac, total, interval, send) {
            Ok(true) if mode == Mode::Trial => Ok(json!("Контрольный пакет отправлен")),
            Ok(true) => Ok(json!("Включаю компьютер")),
            Ok(false) => Ok(json!("Команда включения уже отправлена")),
            Err(msg) if method == "command" => Ok(json!(msg)),
            Err(msg) => Err(msg),
        }
    }
}

// One task per destination. First send completes before replying to the core.
fn schedule<F: FnMut(u8) + Send + 'static>(
    jobs: &mut BTreeMap<Mac, JoinHandle<()>>,
    mac: Mac,
    total: u8,
    interval: Duration,
    first: impl FnOnce() -> Result<F, String>,
) -> Result<bool, String> {
    jobs.retain(|_, h| !h.is_finished());
    if jobs.contains_key(&mac) {
        return Ok(false);
    }
    let send = first()?;
    let task = tokio::spawn(async move {
        wol::repeat(total, interval, send).await;
        // Suppress a delayed second call from the model, even in one-packet mode.
        tokio::time::sleep(Duration::from_secs(3)).await;
    });
    jobs.insert(mac, task);
    Ok(true)
}

struct Wake(Mutex<State>, Mode);
impl Plugin for Wake {
    fn tools(&self) -> Vec<Value> {
        if self.1 == Mode::Trial {
            return vec![];
        }
        vec![json!({
            "type":"function","name":TOOL,
            "description":"Включить по Wake-on-LAN компьютер, ПК, комп, системник, ноутбук или названный ПК. Вызывай при прямой просьбе включить, запустить или разбудить компьютер. Для явно названного ПК передай точное имя в pc, иначе опусти pc. Не заменяй неизвестное имя компьютером по умолчанию. Не вызывай для вопросов, отрицаний, программ, музыки, света, выключения или перезагрузки. Успех означает отправку команды, загрузка не проверяется.",
            "parameters":{"type":"object","properties":{"pc":{"type":"string","description":"Имя компьютера из списка владельца"}},"additionalProperties":false}
        })]
    }
    fn request(&self, method: &str, params: Value) -> Response<'_> {
        let result = self
            .0
            .lock()
            .map_err(|_| "Сервис недоступен.".to_owned())
            .and_then(|mut state| state.dispatch(self.1, method, &params));
        Box::pin(async move { result })
    }
    fn configure(&self, settings: Map<String, Value>) {
        if let Ok(mut state) = self.0.lock() {
            state.cancel();
            *state = State::new(&settings);
            eprintln!(
                "{}: настройки перечитаны, прежние досылы отменены",
                self.1.label()
            );
        }
    }
    fn stop(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.cancel();
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    process::serve(|init| {
        let path = std::env::current_exe().map_err(|_| "Не удалось определить путь плагина.")?;
        let mode = Mode::from_exe(&path)?;
        Ok(Box::new(Wake(Mutex::new(State::new(&init.settings)), mode)))
    })
    .await
}

#[cfg(test)]
mod tests;
