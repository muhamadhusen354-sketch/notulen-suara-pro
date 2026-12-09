//! Katalog & pengunduh model Whisper (ggml). Model diunduh sekali, bukan ikut di installer.
use crate::store;
use futures_util::StreamExt;
use serde::Serialize;
use std::{fs, io::Write, path::PathBuf};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone, Copy)]
pub struct ModelInfo { pub id: &'static str, pub file: &'static str, pub mb: u32, pub desc: &'static str }

pub const MODELS: [ModelInfo; 3] = [
    ModelInfo { id: "small",  file: "ggml-small-q5_1.bin",           mb: 190, desc: "Tercepat, akurasi dasar (PC lawas)" },
    ModelInfo { id: "medium", file: "ggml-medium-q5_0.bin",          mb: 539, desc: "Seimbang" },
    ModelInfo { id: "turbo",  file: "ggml-large-v3-turbo-q5_0.bin",  mb: 574, desc: "REKOMENDASI: cepat & akurat" },
];

pub fn find(id: &str) -> Option<ModelInfo> { MODELS.iter().copied().find(|m| m.id == id) }

pub fn path(app: &AppHandle, m: &ModelInfo) -> PathBuf { store::dir(app, "models").join(m.file) }

pub fn installed(app: &AppHandle, m: &ModelInfo) -> bool {
    fs::metadata(path(app, m)).map(|x| x.len() as f64 >= m.mb as f64 * 1.0e6 * 0.95).unwrap_or(false)
}

pub async fn download(app: &AppHandle, id: &str) -> Result<(), String> {
    let m = find(id).ok_or("Model tidak dikenal")?;
    if installed(app, &m) { return Ok(()); }
    let dest = path(app, &m);
    let tmp = dest.with_extension("part");
    let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}", m.file);
    let resp = reqwest::get(&url).await.map_err(|e| format!("Gagal terhubung: {e}"))?;
    if !resp.status().is_success() { return Err(format!("Server menolak unduhan ({})", resp.status())); }
    let total = resp.content_length().unwrap_or(0);
    let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let (mut got, mut last) = (0u64, 0u64);
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let c = chunk.map_err(|e| format!("Unduhan terputus: {e}"))?;
        f.write_all(&c).map_err(|e| e.to_string())?;
        got += c.len() as u64;
        let pct = if total > 0 { got * 100 / total } else { 0 };
        if pct != last { last = pct; let _ = app.emit("model_progress", serde_json::json!({"id": id, "pct": pct})); }
    }
    drop(f);
    if total > 0 && got != total { let _ = fs::remove_file(&tmp); return Err("Unduhan tidak lengkap, coba lagi.".into()); }
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    let _ = app.emit("model_progress", serde_json::json!({"id": id, "pct": 100}));
    Ok(())
}
