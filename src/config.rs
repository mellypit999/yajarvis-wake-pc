use crate::{Map, Value, phrase::normalize};
use std::collections::BTreeMap;

pub type Mac = [u8; 6];
pub type List = BTreeMap<String, Mac>;

pub struct Config {
    pub armed: bool,
    pub pcs: List,
    pub default: Mac,
    pub burst: u8,
    pub interval: u8,
}

// Only canonical ASCII hex octets separated by colons. Reject multicast and zero.
fn parse_mac(s: &str) -> Option<Mac> {
    if s.len() != 17 || !s.is_ascii() {
        return None;
    }
    let mut parts = s.split(':');
    let mut mac = [0; 6];
    for byte in &mut mac {
        let pair = parts.next()?;
        if pair.len() != 2 || !pair.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    (parts.next().is_none() && mac != [0; 6] && mac[0] & 1 == 0).then_some(mac)
}

pub fn name(s: &str) -> Option<String> {
    if s.len() > 192
        || !s
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
    {
        return None;
    }
    let key = normalize(s);
    (!key.is_empty() && key.chars().count() <= 48).then_some(key)
}

fn number(
    settings: &Map<String, Value>,
    key: &str,
    label: &str,
    default: u8,
    max: u8,
) -> Result<u8, String> {
    let Some(value) = settings.get(key) else {
        return Ok(default);
    };
    if let Some(n) = value.as_f64() {
        if n.fract() == 0.0 && n >= 1.0 && n <= max as f64 {
            return Ok(n as u8);
        }
    }
    Err(format!("{label} — целое число от 1 до {max}."))
}

impl Config {
    pub fn parse(settings: &Map<String, Value>) -> Result<Self, String> {
        let mut pcs = List::new();
        let raw = settings.get("pcs").and_then(Value::as_str).unwrap_or("");
        if raw.len() > 8192 {
            return Err("Список длиннее 8192 байт.".into());
        }
        for (index, line) in raw.lines().enumerate() {
            let row = index + 1;
            if line.trim().is_empty() {
                continue;
            }
            if pcs.len() >= 32 {
                return Err("Допускается до 32 компьютеров.".into());
            }
            let (left, right) = line
                .split_once('=')
                .ok_or_else(|| format!("Строка {row}. Нужна запись «имя = MAC»."))?;
            let key = name(left.trim())
                .ok_or_else(|| format!("Строка {row}. Проверьте имя, допускается до 48 знаков."))?;
            let mac = parse_mac(right.trim()).ok_or_else(|| {
                format!("Строка {row}. Нужен индивидуальный MAC из шести пар HEX через двоеточие.")
            })?;
            if pcs.insert(key, mac).is_some() {
                return Err(format!("Строка {row}. Имя повторяется."));
            }
        }
        let Some(first) = pcs.values().next() else {
            return Err(
                "Список компьютеров пуст. Добавьте хотя бы одну строку «имя = MAC».".into(),
            );
        };
        let default_name = match settings.get("default_pc") {
            None => "",
            Some(v) => v.as_str().ok_or("Проверьте имя ПК по умолчанию.")?.trim(),
        };
        let default = if default_name.is_empty() && pcs.len() == 1 {
            *first
        } else {
            *name(default_name)
                .as_ref()
                .and_then(|k| pcs.get(k))
                .ok_or("Укажите имя компьютера по умолчанию из списка.")?
        };
        let armed = match settings.get("armed") {
            None => false,
            Some(v) => v.as_bool().ok_or("Проверьте переключатель включения.")?,
        };
        Ok(Self {
            pcs,
            default,
            armed,
            burst: number(settings, "burst", "Количество пакетов", 4, 6)?,
            interval: number(settings, "interval", "Интервал", 2, 10)?,
        })
    }
}
