use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::process::exit;

const HELP: &str = "envdrift — сравнение .env файлов

Использование:
  envdrift [--no-color] [--strict] <эталон> <целевой> [<целевой>...]

Параметры:
  --help        показать эту справку
  --no-color    отключить ANSI-цвета
  --strict      считать заглушки и пустые значения расхождением

Коды возврата: 0 — расхождений нет, 1 — найдены расхождения, 2 — ошибка";

type Env = BTreeMap<String, String>;

fn parse_env(path: &str) -> Result<Env, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("не удалось прочитать '{}': {}", path, e))?;
    let mut map = Env::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim_start).unwrap_or(line);
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("{}:{}: неверный формат строки (ожидалось KEY=VALUE): {}", path, i + 1, raw))?;
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("{}:{}: недопустимое имя переменной '{}'", path, i + 1, k));
        }
        let v = v.trim();
        let v = if v.len() >= 2 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\'')) {
            v[1..v.len() - 1].to_string()
        } else {
            match v.find(" #") {
                Some(p) => v[..p].trim_end().to_string(),
                None => v.to_string(),
            }
        };
        map.insert(k.to_string(), v);
    }
    Ok(map)
}

fn is_placeholder(v: &str) -> bool {
    let l = v.to_lowercase();
    l == "changeme" || l == "todo" || l == "xxx" || l.starts_with("your_") || l.starts_with("xxx")
}

fn mask(key: &str, v: &str) -> String {
    if v.is_empty() {
        return "<пусто>".into();
    }
    let k = key.to_uppercase();
    let secret = ["KEY", "SECRET", "TOKEN", "PASS", "PWD", "PRIVATE"].iter().any(|s| k.contains(s));
    if !secret {
        return v.chars().take(24).collect();
    }
    let chars: Vec<char> = v.chars().collect();
    let head: String = chars.iter().take(3.min(chars.len() / 3)).collect();
    let tail: String = chars[chars.len().saturating_sub(2.min(chars.len() / 3))..].iter().collect();
    format!("{}••••{}", head, tail)
}

fn main() {
    let mut color = true;
    let mut strict = false;
    let mut files = Vec::new();
    for a in env::args().skip(1) {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", HELP);
                return;
            }
            "--no-color" => color = false,
            "--strict" => strict = true,
            s if s.starts_with("--") => {
                eprintln!("ошибка: неизвестный параметр '{}'\n\n{}", s, HELP);
                exit(2);
            }
            _ => files.push(a),
        }
    }
    if files.len() < 2 {
        eprintln!("ошибка: нужно указать эталонный и хотя бы один целевой файл\n\n{}", HELP);
        exit(2);
    }
    let paint = |code: &str, s: &str| if color { format!("\x1b[{}m{}\x1b[0m", code, s) } else { s.to_string() };
    let load = |p: &str| parse_env(p).unwrap_or_else(|e| {
        eprintln!("ошибка: {}", e);
        exit(2);
    });
    let base = load(&files[0]);
    let mut drift = false;
    for target in &files[1..] {
        let t = load(target);
        println!("{}", paint("1", &format!("== {} → {} ==", files[0], target)));
        println!("{:<3}{:<28}{:<24}{}", "", "ПЕРЕМЕННАЯ", "ЗНАЧЕНИЕ", "ПРИМЕЧАНИЕ");
        let mut keys: Vec<&String> = base.keys().chain(t.keys()).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            let (icon, val, note, bad) = match (base.contains_key(k), t.get(k)) {
                (true, None) => (paint("31", "✗"), String::new(), "отсутствует", true),
                (false, Some(v)) => (paint("33", "?"), mask(k, v), "лишняя", true),
                (_, Some(v)) if v.is_empty() => (paint("33", "?"), mask(k, v), "пустое значение", strict),
                (_, Some(v)) if is_placeholder(v) => (paint("33", "?"), mask(k, v), "заглушка", strict),
                (_, Some(v)) => (paint("32", "✓"), mask(k, v), "", false),
                _ => continue,
            };
            drift |= bad;
            println!("{:<3}{:<28}{:<24}{}", icon, k, val, note);
        }
        println!();
    }
    if drift {
        eprintln!("{}", paint("31", "найдены расхождения"));
        exit(1);
    }
    println!("{}", paint("32", "расхождений нет"));
}
