use crate::config::{List, Mac};

pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| {
            if c == 'ё' {
                'е'
            } else if c.is_alphanumeric() {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn verb(w: &str) -> bool {
    matches!(
        w,
        "включи"
            | "включите"
            | "включай"
            | "включайте"
            | "включить"
            | "включика"
            | "запусти"
            | "запустите"
            | "запускай"
            | "запускайте"
            | "запустить"
            | "разбуди"
            | "разбудите"
            | "разбудить"
            | "буди"
            | "будите"
            | "вруби"
            | "врубите"
            | "врубай"
            | "врубить"
            | "подними"
            | "поднимите"
            | "поднимай"
            | "поднять"
            | "оживи"
            | "оживить"
            | "пробуди"
            | "пробудить"
            | "стартани"
            | "стартануть"
            | "заведи"
            | "завести"
    )
}

fn device(w: &str) -> bool {
    matches!(
        w,
        "компьютер"
            | "комп"
            | "пк"
            | "pc"
            | "pk"
            | "системник"
            | "десктоп"
            | "машина"
            | "машину"
            | "ноут"
            | "ноутбук"
            | "лэптоп"
            | "лаптоп"
            | "тачка"
            | "тачку"
            | "писюк"
            | "стационарник"
            | "стационар"
    )
}

// Remove only known edge words, never discard an arbitrary target or a negation.
fn filler(w: &str) -> bool {
    matches!(
        w,
        "пожалуйста"
            | "пож"
            | "пж"
            | "плиз"
            | "плз"
            | "можешь"
            | "можете"
            | "можно"
            | "ну"
            | "давай"
            | "давайте"
            | "ка"
            | "срочно"
            | "скорее"
            | "быстрее"
            | "побыстрее"
            | "поскорее"
            | "сейчас"
            | "немедленно"
            | "свой"
            | "мой"
            | "наш"
            | "этот"
            | "мою"
            | "моя"
            | "эту"
            | "свою"
            | "мне"
    )
}
fn trim<'a>(mut words: &'a [&'a str]) -> &'a [&'a str] {
    loop {
        words = match words {
            ["будь", "добр" | "добра", tail @ ..] | ["будьте", "добры", tail @ ..] => {
                tail
            }
            [head @ .., "будь", "добр" | "добра"] | [head @ .., "будьте", "добры"] => {
                head
            }
            [w, tail @ ..] if filler(w) => tail,
            [head @ .., w] if filler(w) => head,
            _ => return words,
        };
    }
}

pub fn resolve(text: &str, pcs: &List, default: Mac) -> Option<Mac> {
    if text.len() > 1024 {
        return None;
    }
    let clean = normalize(text);
    let tokens: Vec<_> = clean.split_whitespace().collect();
    let mut words = match tokens.as_slice() {
        ["джарвис" | "jarvis" | "алиса", tail @ ..] => tail,
        all => all,
    };
    words = trim(words);
    if let ["не", "мог" | "могла" | "могли", "бы", tail @ ..] = words {
        words = trim(match tail {
            ["ты" | "вы", rest @ ..] => rest,
            rest => rest,
        });
    }
    let (action, rest) = words.split_first()?;
    if !verb(action)
        || rest
            .iter()
            .any(|w| matches!(*w, "не" | "нет" | "нельзя" | "кроме" | "отмени"))
    {
        return None;
    }
    // An exact configured name wins, including "домашний" and "ноутбук".
    if let Some(mac) = pcs.get(&rest.join(" ")) {
        return Some(*mac);
    }
    let body = trim(rest);
    if let Some(mac) = pcs.get(&body.join(" ")) {
        return Some(*mac);
    }
    let after = match body {
        ["домашний", "компьютер" | "комп" | "пк", tail @ ..] => tail,
        ["системный", "блок", tail @ ..]
        | ["персональный", "компьютер", tail @ ..]
        | ["п", "к", tail @ ..] => tail,
        [w, tail @ ..] if device(w) => tail,
        _ => return pcs.get(&trim(body).join(" ")).copied(),
    };
    if after.is_empty() {
        return Some(default);
    }
    if let Some(mac) = pcs.get(&after.join(" ")) {
        return Some(*mac);
    }
    let target = trim(after);
    if target.is_empty() {
        Some(default)
    } else {
        pcs.get(&target.join(" ")).copied()
    }
}
