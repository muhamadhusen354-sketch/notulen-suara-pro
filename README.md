# Notulen Suara Pro (Tauri 2 + Rust)

Rekam / impor audio rapat → transkrip Bahasa Indonesia → notulen resmi → ekspor **.docx** asli.
Mesin lokal (whisper.cpp, offline) atau cloud (Groq/OpenAI). Tanpa Python, tanpa ffmpeg.exe, tanpa DLL terpisah.

> **STATUS JUJUR:** kode ditulis tanpa bisa dikompilasi di lingkungan pembuatnya (tidak ada Rust/internet).
> Alat lisensi (`tools/keygen.py`) sudah diuji. Kode Rust & antarmuka **belum pernah di-build**:
> kemungkinan ada beberapa error kompilasi kecil (terutama API crate `whisper-rs`, `cpal`, `zip`).
> Jalankan `cargo check`, kirim keluaran error apa adanya, dan akan diperbaiki sampai bersih.

## Prasyarat build (Windows 10/11, sekali saja)
1. Rust: https://rustup.rs
2. Visual Studio Build Tools 2022 → workload **Desktop development with C++**
3. **CMake** (https://cmake.org) dan **LLVM/Clang** (https://llvm.org) — wajib untuk mesin lokal (whisper.cpp). Pastikan ada di PATH.
4. `cargo install tauri-cli --version "^2"`
(WebView2 sudah bawaan Windows 10/11; installer akan mengunduhnya otomatis bila belum ada.)

## Menjalankan
```
cargo check --manifest-path src-tauri/Cargo.toml     # cek dulu, lebih cepat
cargo tauri dev                                      # jalankan mode pengembangan
cargo tauri build                                    # installer .exe (NSIS) di src-tauri/target/release/bundle/nsis/
cargo tauri build -- --no-default-features           # varian SUPER RINGAN: cloud saja, tanpa whisper.cpp
```

## Sebelum dijual — WAJIB
1. `cd tools && pip install cryptography && python keygen.py init`
   → salin baris `const PUBKEY...` ke `src-tauri/src/license.rs`. **Simpan `tools/private.key` offline, jangan pernah dibagikan.**
2. Cabut API key Groq lama yang ada di `config.json` versi lama (lihat REKOMENDASI_BISNIS.md).
3. Beri lisensi ke pelanggan: pelanggan mengirim "ID komputer" (Pengaturan > Lisensi), Anda jalankan  
   `python keygen.py make --name "Nama Pelanggan" --machine <ID> --days 365`  → kirim kodenya.

## Versi Android (cloud saja)
Dibangun otomatis di GitHub Actions: `.github/workflows/build-android.yml`
(tab **Actions → "Build Android (Tauri)" → Run workflow**). Hasilnya berkas **`.apk`** pada bagian *Artifacts*.
- Android memakai mesin **Cloud** saja (mesin lokal tidak disertakan) dan **mikrofon** saja
  (perekaman suara sistem tidak tersedia di HP).
- API key disimpan di penyimpanan privat aplikasi (Android tidak memakai Credential Manager).
- Izin mikrofon diminta saat pertama menekan "Rekam Mikrofon".
- APK yang keluar adalah **debug** (langsung bisa dipasang). Untuk Play Store, perlu konfigurasi penandatanganan (keystore).

## Struktur
```
src/                 antarmuka (HTML/CSS/JS murni, ±17 KB, tanpa node_modules)
src-tauri/src/
  audio.rs           decode mp3/m4a/mp4/wav/flac/ogg/mkv (symphonia) + perekam mic & suara sistem (cpal)
  stt.rs             mesin Cloud (multipart API) & Lokal (whisper-rs), potong 10 menit, lewati hening
  llm.rs             notulen via API kompatibel-OpenAI (Gemini/Groq/OpenAI) + prompt dasar
  docx.rs            penulis .docx (judul, tebal, butir, tabel)
  models.rs          unduh model Whisper sekali (small/medium/turbo)
  store.rs           pengaturan, riwayat, API key → Windows Credential Manager
  license.rs         lisensi offline Ed25519 + masa percobaan 14 hari
tools/keygen.py      pembuat kode lisensi (di komputer Anda saja)
```

## Batasan yang diketahui
- **Android**: tombol ekspor (.docx/.pdf/.md) masih menyimpan ke jalur file Windows, belum memakai
  pemilih berkas Android — perlu penyesuaian (simpan lalu bagikan). Transkrip & notulen tetap normal.
- File **WebM/Opus** (mis. rekaman browser) belum bisa di-decode; rekaman dari dalam aplikasi sudah WAV. Konversi file lain ke mp3/m4a/wav.
- Pemotongan tiap 10 menit bisa memotong satu kata di batas; perbaikan: potong di titik hening (VAD) — lihat roadmap.
- Masa percobaan bisa dilewati dengan mengubah jam sistem / menghapus `lisensi.json`. Cukup untuk awal; untuk pasar lebih besar tambahkan aktivasi online.
- Kecepatan mesin lokal belum diukur; build bawaan whisper-rs tidak memakai OpenBLAS seperti paket lama. Bandingkan pada PC target.
