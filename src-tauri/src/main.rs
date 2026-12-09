#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio; mod docx; mod license; mod llm; mod models; mod pdf; mod store; mod stt;

use std::{fs, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}};
use tauri::{AppHandle, State};

pub struct AppState { busy: AtomicBool, cancel: Arc<AtomicBool>, rec: Mutex<Option<audio::Recorder>> }

/// Pastikan flag `busy` selalu dilepas walau terjadi error.
struct BusyGuard<'a>(&'a AtomicBool);
impl Drop for BusyGuard<'_> { fn drop(&mut self) { self.0.store(false, Ordering::SeqCst); } }
fn take_busy(st: &AppState) -> Result<BusyGuard<'_>, String> {
    if st.busy.swap(true, Ordering::SeqCst) { return Err("Masih ada proses berjalan.".into()); }
    st.cancel.store(false, Ordering::SeqCst);
    Ok(BusyGuard(&st.busy))
}

// ---------------------------------------------------------------- pengaturan & lisensi
#[tauri::command] fn get_settings(app: AppHandle) -> store::Settings { store::load_settings(&app) }
#[tauri::command] fn save_settings(app: AppHandle, settings: store::Settings) -> Result<(), String> { store::save_settings(&app, &settings) }
#[tauri::command] fn set_api_key(app: AppHandle, provider: String, key: String) -> Result<(), String> { store::key_set(&app, &provider, &key) }
#[tauri::command] fn has_api_key(app: AppHandle, provider: String) -> bool { store::key_get(&app, &provider).is_some() }
#[tauri::command] fn license_status(app: AppHandle) -> license::Status { license::status(&app) }
#[tauri::command] fn activate_license(app: AppHandle, key: String) -> Result<license::Status, String> { license::activate(&app, &key) }

// ---------------------------------------------------------------- template bidang
#[derive(serde::Serialize)]
struct TemplateRow { id: &'static str, nama: &'static str }
#[tauri::command]
fn list_templates() -> Vec<TemplateRow> {
    store::TEMPLATES.iter().map(|t| TemplateRow { id: t.id, nama: t.nama }).collect()
}
/// Ambil prompt & glosarium bawaan sebuah bidang untuk mengisi kotak yang bisa diedit.
#[tauri::command]
fn get_template(id: String) -> serde_json::Value {
    let t = store::template(&id);
    serde_json::json!({ "prompt": t.prompt, "glossary": t.glossary })
}

// ---------------------------------------------------------------- perekaman
#[tauri::command]
fn start_recording(app: AppHandle, state: State<AppState>, system: bool) -> Result<(), String> {
    license::ensure(&app)?;
    let mut g = state.rec.lock().unwrap();
    if g.is_some() { return Err("Perekaman sudah berjalan.".into()); }
    let path = store::dir(&app, "rekaman").join(format!("rapat_{}.wav", store::now_ms()));
    *g = Some(audio::Recorder::start(path, system)?);
    Ok(())
}
#[tauri::command]
fn stop_recording(state: State<AppState>) -> Result<String, String> {
    let r = state.rec.lock().unwrap().take().ok_or("Tidak sedang merekam.")?;
    r.stop()
}

// ---------------------------------------------------------------- transkripsi
#[tauri::command]
async fn transcribe(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<String, String> {
    license::ensure(&app)?;
    let _g = take_busy(&state)?;
    let cancel = state.cancel.clone();
    let s = store::load_settings(&app);
    let tmp: PathBuf = store::dir(&app, "tmp").join(format!("{}.wav", store::now_ms()));

    stt::progress(&app, 1, "Membaca & mengonversi audio…");
    let (src, dst, c2, a2) = (PathBuf::from(&path), tmp.clone(), cancel.clone(), app.clone());
    let total = tauri::async_runtime::spawn_blocking(move || {
        audio::decode_to_wav(&src, &dst, &c2, |p| stt::progress(&a2, p * 15 / 100, "Membaca & mengonversi audio…"))
    }).await.map_err(|e| e.to_string())??;

    let result = if s.engine == "cloud" {
        match store::key_get(&app, &s.stt_provider) {
            Some(key) => stt::cloud(&app, &s, &key, &tmp, total, &cancel).await,
            None => Err(format!("API key {} belum diisi (Pengaturan).", s.stt_provider)),
        }
    } else {
        match models::find(&s.local_model) {
            None => Err("Model lokal tidak valid.".to_string()),
            Some(m) if !models::installed(&app, &m) => Err(format!("Model '{}' belum diunduh. Buka Pengaturan > Model lokal.", m.id)),
            Some(m) => {
                let (a2, s2, mp, w2, c2) = (app.clone(), s.clone(), models::path(&app, &m), tmp.clone(), cancel.clone());
                tauri::async_runtime::spawn_blocking(move || stt::local(&a2, &s2, &mp, &w2, total, c2))
                    .await.map_err(|e| e.to_string())?
            }
        }
    };
    let _ = fs::remove_file(&tmp);
    stt::progress(&app, 100, "Selesai.");
    Ok(stt::clean_repeats(result?.trim()))
}
#[tauri::command] fn cancel_job(state: State<AppState>) { state.cancel.store(true, Ordering::SeqCst); }

// ---------------------------------------------------------------- notulen
#[tauri::command]
fn build_prompt(app: AppHandle, meta: serde_json::Value, transcript: String) -> String {
    llm::build_prompt(&store::load_settings(&app), &meta, &transcript)
}
#[tauri::command]
async fn generate_notes(app: AppHandle, meta: serde_json::Value, transcript: String) -> Result<String, String> {
    license::ensure(&app)?;
    if transcript.trim().is_empty() { return Err("Transkrip masih kosong.".into()); }
    let s = store::load_settings(&app);
    let key = store::key_get(&app, &s.llm_provider).ok_or(format!("API key {} belum diisi (Pengaturan).", s.llm_provider))?;
    llm::chat(store::provider_base(&s.llm_provider), &key, &s.llm_model, &llm::build_prompt(&s, &meta, &transcript)).await
}

// ---------------------------------------------------------------- ekspor & riwayat
#[tauri::command]
fn export_docx(path: String, markdown: String) -> Result<(), String> { fs::write(path, docx::markdown_to_docx(&markdown)?).map_err(|e| e.to_string()) }
#[tauri::command]
fn export_pdf(path: String, markdown: String) -> Result<(), String> { fs::write(path, pdf::markdown_to_pdf(&markdown)?).map_err(|e| e.to_string()) }
#[tauri::command]
fn save_text(path: String, text: String) -> Result<(), String> { fs::write(path, text).map_err(|e| e.to_string()) }
#[tauri::command] fn save_meeting(app: AppHandle, meeting: store::Meeting) -> Result<String, String> { store::meeting_save(&app, meeting) }
#[tauri::command] fn list_meetings(app: AppHandle) -> Vec<store::MeetingMeta> { store::meeting_list(&app) }
#[tauri::command] fn load_meeting(app: AppHandle, id: String) -> Result<store::Meeting, String> { store::meeting_load(&app, &id) }
#[tauri::command] fn delete_meeting(app: AppHandle, id: String) { store::meeting_delete(&app, &id) }

// ---------------------------------------------------------------- model lokal
#[derive(serde::Serialize)]
struct ModelRow { #[serde(flatten)] info: models::ModelInfo, installed: bool }
#[tauri::command]
fn list_models(app: AppHandle) -> Vec<ModelRow> {
    models::MODELS.iter().map(|m| ModelRow { info: *m, installed: models::installed(&app, m) }).collect()
}
#[tauri::command]
async fn download_model(app: AppHandle, id: String) -> Result<(), String> { models::download(&app, &id).await }

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState { busy: AtomicBool::new(false), cancel: Arc::new(AtomicBool::new(false)), rec: Mutex::new(None) })
        .invoke_handler(tauri::generate_handler![
            get_settings, save_settings, set_api_key, has_api_key, license_status, activate_license,
            list_templates, get_template,
            start_recording, stop_recording, transcribe, cancel_job, build_prompt, generate_notes,
            export_docx, export_pdf, save_text, save_meeting, list_meetings, load_meeting, delete_meeting,
            list_models, download_model
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Notulen Suara Pro");
}
