# Rekomendasi sebelum menjual Notulen Suara

## 0. DARURAT — API key bocor
`config.json` di zip yang Anda kirim berisi **API key Groq asli** (awalan `gsk_sB1A…`). Siapa pun yang menerima zip itu bisa memakainya dengan kuota/akun Anda.
**Langkah: buka console.groq.com/keys → hapus (revoke) key itu → buat yang baru.** Jangan pernah menyertakan config berisi key dalam paket yang dibagikan. Versi baru menyimpan key di Windows Credential Manager, bukan file teks.

## 1. Masalah versi lama bila dijual ke umum
| Masalah | Dampak | Versi baru |
|---|---|---|
| Wajib terpasang Python + pip + tkinter | Pembeli awam gagal instal | Satu installer .exe |
| ±176 MB biner (ffmpeg 110 MB, OpenBLAS 51 MB, 11 DLL) | Unduhan/penyimpanan berat | ffmpeg & DLL dihapus (decoder Rust murni) |
| Jalur tetap `D:\5 APLIKASI\...`, buka via Edge `--app` | Rapuh di PC lain | Jendela native Tauri |
| Key tertanam di config.json | Kebocoran & penyalahgunaan | Credential Manager, key milik pembeli |
| Notulen = salin prompt manual ke chatbot | Alur panjang | Tombol "Buat Notulen" (tetap ada opsi salin) |
| Ekspor `.doc` berupa HTML | Format kadang berantakan | `.docx` asli |
| Tanpa lisensi/updater/riwayat | Tidak bisa dijual | Lisensi offline, trial 14 hari, riwayat |
| ffmpeg.exe ikut dibagikan | Kewajiban lisensi LGPL/GPL | Tidak ada lagi |

Perkiraan ukuran (BELUM diukur, build belum pernah dijalankan): installer Tauri tipikal 3–6 MB; dengan whisper.cpp & decoder kira-kira 10–20 MB. **Model Whisper (190–574 MB) tetap diunduh terpisah** — itu inti akurasi dan tidak bisa dikecilkan tanpa menurunkan mutu.

## 2. Model bisnis (saran, bukan jaminan pasar)
- **Posisi jual terkuat: privasi.** Rapat kontraktor/konsultan/pemerintah sering rahasia. "Offline, rekaman tidak keluar dari laptop" adalah pembeda yang tidak bisa ditiru layanan cloud.
- **Jangan jual dengan key Anda.** Pakai BYOK (pembeli isi key sendiri; Groq/Gemini punya tier gratis) atau mesin lokal. Bila ingin menyediakan cloud, butuh server proxy + langganan — itu komitmen biaya & dukungan terpisah.
- **Harga:** mulai dengan lisensi tahunan per PC (update + glosarium) dan paket tim; uji dulu dengan 5–10 pelanggan sebelum menetapkan angka.
- **Upsell:** paket glosarium per bidang (sipil, marine, hukum, medis), template notulen berkop perusahaan.

## 3. Legal & distribusi
- Whisper (model & whisper.cpp) berlisensi MIT; Tauri MIT/Apache; cpal Apache-2.0; symphonia **MPL-2.0** (cukup cantumkan notice bila tidak diubah). Buat `THIRD_PARTY_NOTICES.txt` (`cargo install cargo-about`). Saya bukan penasihat hukum: konsultasikan EULA, kebijakan privasi, dan UU PDP.
- **Code signing** (sertifikat OV/EV): tanpa itu Windows SmartScreen menampilkan peringatan "tidak dikenal" dan menurunkan konversi pembelian.
- Tambahkan auto-update (`tauri-plugin-updater`) sebelum rilis publik agar bug bisa diperbaiki cepat.
- Syarat layanan Groq/Google/OpenAI: pembeli memakai key sendiri sehingga Anda tidak menjual-ulang API mereka.

## 4. Tes wajib sebelum jual
1. Bandingkan akurasi (WER) pada 5 rekaman rapat nyata: lokal turbo vs cloud, dengan & tanpa glosarium.
2. File 2–3 jam: pantau RAM & waktu proses di PC kelas menengah (i3/i5, 8 GB).
3. Windows 10 bersih, tanpa Rust/Python; mikrofon & "rekam suara sistem" dengan headset dan speaker.
4. Antivirus false-positive (build baru yang belum bertanda tangan sering terkena).
5. Alur: trial habis → lisensi → pindah PC.

## 5. Roadmap yang paling menambah nilai
1. **Pemisahan pembicara (diarization)** — pembeda besar untuk notulen (siapa bilang apa).
2. **VAD** (Silero) — potong di titik hening, buang jeda, lebih cepat & tanpa kata terpotong.
3. Build **GPU (Vulkan)** untuk mesin lokal — kecepatan berkali lipat di PC yang punya GPU.
4. Ekspor ke template .docx perusahaan; pengingat action item.
5. Aktivasi lisensi online + dashboard pelanggan (setelah ada ±50 pengguna).
