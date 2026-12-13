use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering::SeqCst},
};

fn parse(v: Value) -> Result<Config, String> {
    Config::parse(v.as_object().unwrap())
}
const ONE: &str = "домашний = 02:00:00:00:00:01";
#[test]
fn old_77_phrases() {
    let pcs = config::List::from([
        ("default".into(), [2; 6]),
        ("рабочий".into(), [4; 6]),
        ("сервер".into(), [6; 6]),
    ]);
    let mut count = [0, 0];
    for (n, line) in include_str!("../tests/phrases.tsv").lines().enumerate() {
        let (key, s) = line.split_once('\t').unwrap();
        let result = phrase::resolve(s, &pcs, pcs["default"]);
        let expected = if key == "-" { None } else { Some(pcs[key]) };
        assert_eq!(result, expected, "{} {s}", n + 1);
        count[result.is_some() as usize] += 1;
    }
    assert_eq!(count, [22, 55]);
}

#[test]
fn names_and_refusals() {
    let list = config::List::from([
        ("домашний".into(), [4; 6]),
        ("сервер номер 2".into(), [6; 6]),
    ]);
    for s in [
        "не включи компьютер",
        "не надо запускать пк",
        "включи пк неизвестный",
        "включи сервер",
        "включи пк не сейчас",
        "включи пк и свет",
        "нельзя включить пк",
        "включи чужой компьютер",
        "включи компьютер кроме домашнего",
    ] {
        assert_eq!(phrase::resolve(s, &list, [2; 6]), None, "{s}");
    }
    for s in [
        "Включи домашний",
        "включи компьютер Домашний, пожалуйста",
        "запусти пожалуйста домашний",
    ] {
        assert_eq!(phrase::resolve(s, &list, [2; 6]), Some([4; 6]), "{s}");
    }
    assert_eq!(
        phrase::resolve("не мог бы ты запустить ПК сервер-номер 2", &list, [2; 6]),
        Some([6; 6])
    );
    for v in [
        "вруби",
        "заведи",
        "запускайте",
        "пробуди",
        "стартани",
        "включика",
        "подними",
        "буди",
    ] {
        assert_eq!(
            phrase::resolve(&format!("Джарвис, {v}   КОМП!"), &list, [2; 6]),
            Some([2; 6])
        );
    }
}

#[test]
fn invalid_mac() {
    for s in [
        "",
        "00:00:00:00:00:00",
        "FF:FF:FF:FF:FF:FF",
        "01:22:33:44:55:66",
        "02:00:00:00:00",
        "02:00:00:00:00:001",
        "0:00:00:00:00:01",
        "02:00:00:00:00:+1",
        "02:00:00:00:00:а",
        "02:00:00:00:00:GG",
        "02-00-00-00-00-01",
        "02:00:00:00:00:01;",
        "0x:00:00:00:00:01",
        "02:00:00:00:00:01:02",
    ] {
        let err = parse(json!({"pcs":format!("{ONE}\nвторой = {s}")}))
            .err()
            .unwrap();
        assert!(err.contains("Строка 2"));
        assert!(!err.contains("02:00"));
    }
}
#[test]
fn settings() {
    let c = parse(json!({"pcs":ONE})).unwrap();
    assert_eq!(
        (c.armed, c.default, c.burst, c.interval),
        (false, [2, 0, 0, 0, 0, 1], 4, 2)
    );
    let pcs = format!("{ONE}\r\nСервер-2 = aA:bB:00:00:00:02\r\n");
    assert!(parse(json!({"pcs":pcs})).is_err());
    let c = parse(json!({"pcs":pcs,"default_pc":"СЕРВЕР 2","armed":true,"burst":6,"interval":10}))
        .unwrap();
    assert_eq!(c.default, [170, 187, 0, 0, 0, 2]);
    for bad in [
        json!({}),
        json!({"pcs":"  "}),
        json!({"pcs":ONE,"default_pc":"нет"}),
        json!({"pcs":ONE,"interval":11}),
        json!({"pcs":ONE,"interval":0}),
        json!({"pcs":ONE,"burst":7}),
        json!({"pcs":ONE,"burst":1.5}),
        json!({"pcs":ONE,"burst":0}),
        json!({"pcs":ONE,"armed":"true"}),
        json!({"pcs":format!("{ONE}\nДОМАШНИЙ=02:00:00:00:00:02")}),
    ] {
        assert!(parse(bad).is_err());
    }
}

#[test]
fn rpc_cannot_use_unlisted_destinations() {
    let mut s = State::new(json!({"pcs":ONE,"armed":true}).as_object().unwrap());
    for args in [
        json!({"pc":"другой"}),
        json!({"pc":false}),
        json!({"pc":null}),
        json!({"pc":" "}),
        json!({"mac":"fake"}),
        json!({"ip":"invalid"}),
    ] {
        assert!(
            s.dispatch(
                Mode::Primary,
                "tool",
                &json!({"name":TOOL,"arguments":args})
            )
            .is_err()
        );
    }
    assert_eq!(
        s.dispatch(Mode::Primary, "command", &json!("включи пк чужой"))
            .unwrap(),
        Value::Null
    );
    assert!(s.jobs.is_empty());
    let mut off = State::new(json!({"pcs":ONE}).as_object().unwrap());
    assert_eq!(
        off.dispatch(Mode::Primary, "command", &json!("включи ПК"))
            .unwrap(),
        Value::Null
    );
    assert!(
        off.dispatch(Mode::Primary, "tool", &json!({"name":TOOL,"arguments":{}}))
            .is_err()
    );
}

#[tokio::test]
async fn series_duplicate_and_cancellation() {
    let mut s = State::new(&Map::new());
    let mac = [2; 6];
    let ticks = Arc::new(AtomicU8::new(0));
    let gap = Duration::from_millis(5);
    let first = || {
        ticks.fetch_add(1, SeqCst);
        let count = ticks.clone();
        Ok(move |_| {
            count.fetch_add(1, SeqCst);
        })
    };
    assert!(schedule(&mut s.jobs, mac, 4, gap, first).unwrap());
    assert!(!schedule(&mut s.jobs, mac, 4, gap, first).unwrap());
    assert_eq!(ticks.load(SeqCst), 1);
    tokio::time::timeout(Duration::from_secs(2), async {
        while ticks.load(SeqCst) < 4 {
            tokio::time::sleep(gap).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(ticks.load(SeqCst), 4);
    s.cancel();
    assert!(schedule(&mut s.jobs, mac, 4, gap, first).unwrap());
    let plugin = Wake(Mutex::new(s), Mode::Primary);
    plugin.configure(Map::new());
    tokio::time::sleep(gap * 8).await;
    assert_eq!(ticks.load(SeqCst), 5);
    assert!(plugin.0.lock().unwrap().jobs.is_empty());
}

#[test]
fn separate_profiles_and_no_lua_overlap() {
    use std::path::Path;
    assert!(Mode::from_exe(Path::new("other")).is_err());
    let trial = Mode::from_exe(Path::new("wake-pc-test")).unwrap();
    let primary = Mode::from_exe(Path::new("wake-pc")).unwrap();
    let cfg = parse(json!({"pcs":ONE,"armed":true})).unwrap();
    assert_eq!(trial.select("Контрольный запуск!", &cfg), Some(cfg.default));
    assert_eq!(primary.select("контрольный запуск", &cfg), None);
    for line in include_str!("../tests/phrases.tsv").lines() {
        assert_eq!(trial.select(line.split_once('\t').unwrap().1, &cfg), None);
    }
    assert_eq!(trial.select("отмени контрольный запуск", &cfg), None);
    let mut s = State::new(json!({"pcs":ONE,"armed":true}).as_object().unwrap());
    assert!(
        s.dispatch(trial, "tool", &json!({"name":TOOL,"arguments":{}}))
            .is_err()
    );
    assert!(Wake(Mutex::new(s), trial).tools().is_empty());
    assert_eq!(
        trial.select("контрольный запуск", &parse(json!({"pcs":ONE})).unwrap()),
        None
    );
}
