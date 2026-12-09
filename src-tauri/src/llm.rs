//! Pembuatan notulen lewat API kompatibel-OpenAI (Gemini / Groq / OpenAI) + prompt dasar.
use crate::store::Settings;
use serde_json::{json, Value};
use std::time::Duration;

pub fn build_prompt(s: &Settings, meta: &Value, transcript: &str) -> String {
    let base = if s.prompt.trim().is_empty() { crate::store::DEFAULT_PROMPT } else { s.prompt.as_str() };
    let gl: String = s.glossary.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| format!("- {l}\n")).collect();
    let m: String = meta.as_object().map(|o| o.iter()
        .filter_map(|(k, v)| v.as_str().filter(|x| !x.trim().is_empty()).map(|x| format!("{k}: {x}\n"))).collect())
        .unwrap_or_default();
    let m = if m.is_empty() { "(tidak diisi, tulis 'perlu konfirmasi')\n".to_string() } else { m };
    format!("{base}\n\nGLOSARIUM ISTILAH (acuan ejaan istilah):\n{gl}\n=====\nDATA RAPAT:\n{m}\nTRANSKRIP RAPAT:\n{}", transcript.trim())
}

pub async fn chat(base: &str, key: &str, model: &str, prompt: &str) -> Result<String, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(600)).build().map_err(|e| e.to_string())?;
    let body = json!({"model": model, "temperature": 0.2, "messages": [{"role": "user", "content": prompt}]});
    let r = client.post(format!("{base}/chat/completions")).bearer_auth(key).json(&body)
        .send().await.map_err(|e| format!("Gagal terhubung: {e}"))?;
    let st = r.status();
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    if !st.is_success() {
        let msg = v["error"]["message"].as_str().or_else(|| v[0]["error"]["message"].as_str()).unwrap_or("kesalahan tidak diketahui");
        return Err(format!("API menolak ({st}): {msg}"));
    }
    v["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or_else(|| "Respons AI kosong.".into())
}
