//! Transkripsi: mesin Cloud (Groq/OpenAI, API kompatibel) atau Lokal (whisper.cpp via whisper-rs).
use crate::{audio, store::Settings};
use std::{path::Path, sync::{atomic::{AtomicBool, Ordering}, Arc}, time::Duration};
use tauri::{AppHandle, Emitter};

pub const CHUNK_SEC: u32 = 600; // 10 menit per potongan (WAV 16 kHz ≈ 19 MB < batas upload 25 MB)

pub fn progress(app: &AppHandle, pct: u32, msg: &str) {
    let _ = app.emit("progress", serde_json::json!({"pct": pct, "msg": msg}));
}

/// Daftar istilah glosarium -> prompt awal Whisper (maks ±600 karakter).
pub fn stt_prompt(glossary: &str) -> String {
    let mut s = String::from("Istilah yang sering muncul dalam rapat: ");
    for t in glossary.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if s.len() + t.len() + 2 > 600 { break; }
        s.push_str(t); s.push_str(", ");
    }
    s.trim_end_matches(", ").to_string()
}

/// Buang baris identik berturut-turut (halusinasi khas Whisper).
pub fn clean_repeats(text: &str) -> String {
    let (mut out, mut last): (Vec<&str>, String) = (Vec::new(), String::new());
    for line in text.lines() {
        let key = line.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
            .collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        if !key.is_empty() && key == last { continue; }
        out.push(line);
        if !key.is_empty() { last = key; }
    }
    out.join("\n")
}

fn is_silent(s: &[i16]) -> bool {
    if s.is_empty() { return true; }
    let e: f64 = s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64;
    e.sqrt() < 25.0 // hindari Whisper "berhalusinasi" pada keheningan
}

fn chunks(total: u32) -> Vec<(u32, u32)> {
    let step = CHUNK_SEC * audio::RATE;
    (0..total).step_by(step as usize).map(|st| (st, step.min(total - st))).collect()
}

// ------------------------------------------------------------------ CLOUD
pub async fn cloud(app: &AppHandle, s: &Settings, key: &str, wav: &Path, total: u32, cancel: &AtomicBool) -> Result<String, String> {
    let base = crate::store::provider_base(&s.stt_provider);
    let prompt = stt_prompt(&s.glossary);
    let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
    let parts = chunks(total);
    let mut texts = Vec::new();
    for (i, (st, len)) in parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("Dibatalkan.".into()); }
        progress(app, 15 + (i as u32 * 85 / parts.len() as u32), &format!("Cloud: potongan {} dari {}…", i + 1, parts.len()));
        let samples = audio::read_chunk(wav, *st, *len)?;
        if is_silent(&samples) { continue; }
        let bytes = audio::wav_bytes(&samples)?;
        let mut last_err = String::new();
        let mut ok = None;
        for attempt in 0..4u64 {
            let part = reqwest::multipart::Part::bytes(bytes.clone()).file_name("rapat.wav").mime_str("audio/wav").map_err(|e| e.to_string())?;
            let mut form = reqwest::multipart::Form::new().part("file", part)
                .text("model", s.stt_model.clone()).text("language", "id").text("response_format", "text").text("temperature", "0");
            if !prompt.is_empty() { form = form.text("prompt", prompt.clone()); }
            match client.post(format!("{base}/audio/transcriptions")).bearer_auth(key).multipart(form).send().await {
                Ok(r) if r.status().is_success() => { ok = Some(r.text().await.map_err(|e| e.to_string())?); break; }
                Ok(r) => {
                    let st = r.status();
                    last_err = format!("{st}: {}", r.text().await.unwrap_or_default().chars().take(300).collect::<String>());
                    if st.as_u16() != 429 && !st.is_server_error() { return Err(format!("API menolak ({last_err})")); }
                }
                Err(e) => last_err = e.to_string(),
            }
            tokio::time::sleep(Duration::from_secs(3 * (attempt + 1))).await; // backoff untuk rate-limit
        }
        texts.push(ok.ok_or_else(|| format!("Gagal setelah 4 percobaan: {last_err}"))?.trim().to_string());
    }
    Ok(texts.join("\n\n"))
}

// ------------------------------------------------------------------ LOKAL
#[cfg(feature = "local")]
pub fn local(app: &AppHandle, s: &Settings, model: &Path, wav: &Path, total: u32, cancel: Arc<AtomicBool>) -> Result<String, String> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
    let e2s = |e: whisper_rs::WhisperError| e.to_string();
    progress(app, 15, "Memuat model…");
    let ctx = WhisperContext::new_with_params(model.to_str().ok_or("Path model tidak valid")?, WhisperContextParameters::default()).map_err(e2s)?;
    let mut state = ctx.create_state().map_err(e2s)?;
    let prompt = stt_prompt(&s.glossary);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8) as i32;
    let parts = chunks(total);
    let mut texts = Vec::new();
    for (i, (st, len)) in parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("Dibatalkan.".into()); }
        progress(app, 15 + (i as u32 * 85 / parts.len() as u32), &format!("Lokal: potongan {} dari {}…", i + 1, parts.len()));
        let samples = audio::read_chunk(wav, *st, *len)?;
        if is_silent(&samples) { continue; }
        let pcm: Vec<f32> = samples.iter().map(|&x| x as f32 / 32768.0).collect();
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_language(Some("id"));
        p.set_translate(false);
        p.set_n_threads(threads);
        p.set_no_context(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        if !prompt.is_empty() { p.set_initial_prompt(&prompt); }
        state.full(p, &pcm).map_err(e2s)?;
        let n = state.full_n_segments().map_err(e2s)?;
        for k in 0..n {
            let t = state.full_get_segment_text(k).map_err(e2s)?;
            if !t.trim().is_empty() { texts.push(t.trim().to_string()); }
        }
    }
    Ok(texts.join("\n"))
}

#[cfg(not(feature = "local"))]
pub fn local(_: &AppHandle, _: &Settings, _: &Path, _: &Path, _: u32, _: Arc<AtomicBool>) -> Result<String, String> {
    Err("Build ini tidak menyertakan mesin lokal. Pakai mesin Cloud.".into())
}
