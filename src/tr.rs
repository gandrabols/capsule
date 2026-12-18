// Quick translation: Google's public translate endpoint, MyMemory when that one fails.
use crate::bus::*;

/// Mostly Cyrillic letters: already Russian.
pub fn cyrillic(s: &str) -> bool {
    let (mut c, mut l) = (0, 0);
    for ch in s.chars() { if ch.is_alphabetic() { l += 1; if ('\u{400}'..='\u{4ff}').contains(&ch) { c += 1; } } }
    l > 0 && c * 10 >= l * 4
}

/// Runs in its own thread and answers with Ev::Tr.
pub fn run(bus: Bus, id: u64, text: String) {
    std::thread::spawn(move || {
        let to = "ru";
        let r = google(&text, to).or_else(|| mymemory(&text, to)).ok_or_else(|| "Нет связи с переводчиком".to_string());
        bus.send(Ev::Tr(id, r));
    });
}

/// Pieces of up to ~1200 characters, cut at sentence or line ends so the request stays short.
fn chunks(s: &str) -> Vec<String> {
    let mut v = vec![]; let mut cur = String::new();
    for part in s.split_inclusive(|c| matches!(c, '\n' | '.' | '!' | '?' | ';')) {
        if cur.chars().count() + part.chars().count() > 1200 && !cur.is_empty() { v.push(std::mem::take(&mut cur)); }
        cur.push_str(part);
        while cur.chars().count() > 1200 { let k: String = cur.chars().take(1200).collect(); cur = cur.chars().skip(1200).collect(); v.push(k); }
    }
    if !cur.is_empty() { v.push(cur); }
    v
}

fn google(text: &str, to: &str) -> Option<(String, String)> {
    let (mut out, mut from) = (String::new(), String::new());
    for c in chunks(text) {
        let b = crate::sys::http("translate.googleapis.com", &format!("/translate_a/single?client=gtx&sl=auto&tl={to}&dt=t&q={}", crate::sys::enc(&c)))?;
        let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
        let segs = v[0].as_array()?;
        for s in segs { if let Some(t) = s[0].as_str() { out.push_str(t); } }
        if from.is_empty() { from = v[2].as_str().unwrap_or("").to_string(); }
    }
    (!out.trim().is_empty()).then(|| (out, from))
}

fn mymemory(text: &str, to: &str) -> Option<(String, String)> {
    let low = text.to_lowercase();
    let from = if cyrillic(text) { "ru" }
        else if low.chars().any(|c| "éèêëàâçùûüôîïœ".contains(c)) || [" le ", " la ", " les ", " est ", " je ", " vous ", " pour ", " avec ", " une ", " des "].iter().any(|w| format!(" {low} ").contains(w)) { "fr" }
        else { "en" };
    if from == to { return None }
    let mut out = String::new();
    for c in chunks(text) {
        let c: String = c.chars().take(480).collect();
        let b = crate::sys::http("api.mymemory.translated.net", &format!("/get?q={}&langpair={from}%7C{to}", crate::sys::enc(&c)))?;
        let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
        out.push_str(v["responseData"]["translatedText"].as_str()?); out.push(' ');
    }
    (!out.trim().is_empty()).then(|| (out.trim().to_string(), from.to_string()))
}
