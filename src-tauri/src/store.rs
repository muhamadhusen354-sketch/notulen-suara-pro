//! Pengaturan, API key (Windows Credential Manager), riwayat rapat.
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};
use tauri::{AppHandle, Manager};

/// Preset template notulen per bidang. Menentukan prompt awal & glosarium bawaan
/// yang diisikan ke `Settings.prompt` / `Settings.glossary` saat bidang dipilih.
pub struct Template {
    pub id: &'static str,
    pub nama: &'static str,
    pub prompt: &'static str,
    pub glossary: &'static str,
}

pub static TEMPLATES: [Template; 5] = [
    Template { id: "umum",       nama: "Umum / Korporat",          prompt: include_str!("../resources/templates/umum.txt"),       glossary: include_str!("../resources/glosarium/umum.txt") },
    Template { id: "konstruksi", nama: "Konstruksi / Teknik Sipil", prompt: include_str!("../resources/templates/konstruksi.txt"), glossary: include_str!("../resources/glosarium/konstruksi.txt") },
    Template { id: "kesehatan",  nama: "Kesehatan",                prompt: include_str!("../resources/templates/kesehatan.txt"),  glossary: include_str!("../resources/glosarium/kesehatan.txt") },
    Template { id: "pendidikan", nama: "Pendidikan",               prompt: include_str!("../resources/templates/pendidikan.txt"), glossary: include_str!("../resources/glosarium/pendidikan.txt") },
    Template { id: "bisnis",     nama: "Bisnis / Keuangan",        prompt: include_str!("../resources/templates/bisnis.txt"),     glossary: include_str!("../resources/glosarium/bisnis.txt") },
];

/// Ambil template berdasarkan id; jatuh ke template pertama (Umum) bila tidak dikenal.
pub fn template(id: &str) -> &'static Template {
    TEMPLATES.iter().find(|t| t.id == id).unwrap_or(&TEMPLATES[0])
}

pub const DEFAULT_GLOSSARY: &str = include_str!("../resources/glosarium/umum.txt");
pub const DEFAULT_PROMPT: &str = include_str!("../resources/templates/umum.txt");

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub engine: String,       // "cloud" | "local"
    pub stt_provider: String, // "groq" | "openai"
    pub stt_model: String,
    pub llm_provider: String, // "gemini" | "groq" | "openai"
    pub llm_model: String,
    pub local_model: String,  // id model: small | medium | turbo
    pub template: String,     // id bidang: umum | konstruksi | kesehatan | pendidikan | bisnis
    pub glossary: String,
    pub prompt: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: "local".into(),
            stt_provider: "groq".into(),
            stt_model: "whisper-large-v3".into(),
            llm_provider: "gemini".into(),
            llm_model: "gemini-flash-latest".into(),
            local_model: "turbo".into(),
            template: "umum".into(),
            glossary: DEFAULT_GLOSSARY.into(),
            prompt: DEFAULT_PROMPT.into(),
        }
    }
}

pub fn provider_base(p: &str) -> &'static str {
    match p {
        "openai" => "https://api.openai.com/v1",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta/openai",
        _ => "https://api.groq.com/openai/v1",
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
pub fn now_s() -> u64 { now_ms() / 1000 }

pub fn dir(app: &AppHandle, sub: &str) -> PathBuf {
    let d = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")).join(sub);
    let _ = fs::create_dir_all(&d);
    d
}

pub fn load_settings(app: &AppHandle) -> Settings {
    fs::read_to_string(dir(app, "").join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let j = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    fs::write(dir(app, "").join("settings.json"), j).map_err(|e| e.to_string())
}

// ---- API key ----
// Desktop: disimpan di Credential Manager OS, BUKAN file teks.
// Android: keyring tak punya penyimpanan asli di Android, jadi jatuh ke keys.json
// di folder data aplikasi (tetap di dalam sandbox privat aplikasi).
#[cfg(not(target_os = "android"))]
pub fn key_get(_app: &AppHandle, provider: &str) -> Option<String> {
    keyring::Entry::new("NotulenSuaraPro", provider).ok()?.get_password().ok().filter(|k| !k.is_empty())
}
#[cfg(not(target_os = "android"))]
pub fn key_set(_app: &AppHandle, provider: &str, key: &str) -> Result<(), String> {
    let e = keyring::Entry::new("NotulenSuaraPro", provider).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(key.trim()).map_err(|e| e.to_string())
}

#[cfg(target_os = "android")]
fn keys_path(app: &AppHandle) -> PathBuf { dir(app, "").join("keys.json") }
#[cfg(target_os = "android")]
fn keys_load(app: &AppHandle) -> std::collections::BTreeMap<String, String> {
    fs::read_to_string(keys_path(app)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
#[cfg(target_os = "android")]
pub fn key_get(app: &AppHandle, provider: &str) -> Option<String> {
    keys_load(app).get(provider).filter(|k| !k.is_empty()).cloned()
}
#[cfg(target_os = "android")]
pub fn key_set(app: &AppHandle, provider: &str, key: &str) -> Result<(), String> {
    let mut m = keys_load(app);
    if key.trim().is_empty() { m.remove(provider); } else { m.insert(provider.to_string(), key.trim().to_string()); }
    let j = serde_json::to_string(&m).map_err(|e| e.to_string())?;
    fs::write(keys_path(app), j).map_err(|e| e.to_string())
}

// ---- lisensi / masa percobaan ----
#[derive(Serialize, Deserialize, Default)]
pub struct LicFile { pub first_run: u64, pub key: String }

pub fn lic_load(app: &AppHandle) -> LicFile {
    let p = dir(app, "").join("lisensi.json");
    let mut l: LicFile = fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if l.first_run == 0 {
        l.first_run = now_s();
        lic_save(app, &l);
    }
    l
}
pub fn lic_save(app: &AppHandle, l: &LicFile) {
    if let Ok(j) = serde_json::to_string(l) {
        let _ = fs::write(dir(app, "").join("lisensi.json"), j);
    }
}

// ---- riwayat rapat (satu file JSON per rapat) ----
#[derive(Serialize, Deserialize, Clone)]
pub struct Meeting { pub id: String, pub title: String, pub created: u64, pub transcript: String, pub notes: String }

#[derive(Serialize)]
pub struct MeetingMeta { pub id: String, pub title: String, pub created: u64 }

fn safe_id(id: &str) -> String { id.chars().filter(|c| c.is_ascii_digit()).collect() }

pub fn meeting_save(app: &AppHandle, mut m: Meeting) -> Result<String, String> {
    if m.id.is_empty() { m.id = now_ms().to_string(); }
    if m.created == 0 { m.created = now_s(); }
    let id = safe_id(&m.id);
    m.id = id.clone();
    let j = serde_json::to_string(&m).map_err(|e| e.to_string())?;
    fs::write(dir(app, "riwayat").join(format!("{id}.json")), j).map_err(|e| e.to_string())?;
    Ok(id)
}
pub fn meeting_load(app: &AppHandle, id: &str) -> Result<Meeting, String> {
    let s = fs::read_to_string(dir(app, "riwayat").join(format!("{}.json", safe_id(id)))).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}
pub fn meeting_delete(app: &AppHandle, id: &str) {
    let _ = fs::remove_file(dir(app, "riwayat").join(format!("{}.json", safe_id(id))));
}
pub fn meeting_list(app: &AppHandle) -> Vec<MeetingMeta> {
    let mut v: Vec<MeetingMeta> = fs::read_dir(dir(app, "riwayat"))
        .into_iter().flatten().flatten()
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str::<Meeting>(&s).ok())
        .map(|m| MeetingMeta { id: m.id, title: m.title, created: m.created })
        .collect();
    v.sort_by(|a, b| b.created.cmp(&a.created));
    v
}
