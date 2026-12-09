//! Audio murni Rust: decode (symphonia) -> mono 16 kHz WAV; perekam mikrofon + suara sistem (cpal).
//! Menggantikan ffmpeg.exe (110 MB) dan modul sounddevice Python.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::{
    collections::VecDeque,
    fs::File,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex},
    thread::JoinHandle,
    time::Duration,
};
use symphonia::core::{
    audio::SampleBuffer, codecs::{DecoderOptions, CODEC_TYPE_NULL}, errors::Error as SymErr,
    formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

pub const RATE: u32 = 16_000;
pub const SPEC: hound::WavSpec = hound::WavSpec {
    channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int,
};

fn e2s<E: std::fmt::Display>(e: E) -> String { e.to_string() }
fn to_i16(x: f32) -> i16 { (x.clamp(-1.0, 1.0) * 32767.0) as i16 }

/// Resampler penurun sampel (rata-rata kotak) — cukup untuk ucapan, tanpa dependensi tambahan.
pub struct Resampler { step: f64, pos: f64, sum: f32, n: u32, last: f32 }
impl Resampler {
    pub fn new(in_rate: u32) -> Self { Self { step: in_rate as f64 / RATE as f64, pos: 0.0, sum: 0.0, n: 0, last: 0.0 } }
    pub fn push(&mut self, x: f32, out: &mut Vec<i16>) {
        self.sum += x; self.n += 1; self.pos += 1.0;
        while self.pos >= self.step {
            let v = if self.n > 0 { self.sum / self.n as f32 } else { self.last };
            self.last = v; out.push(to_i16(v));
            self.sum = 0.0; self.n = 0; self.pos -= self.step;
        }
    }
}

/// Decode file apa pun (mp3/m4a/mp4/wav/flac/ogg/mkv) -> WAV mono 16 kHz, streaming (hemat RAM).
pub fn decode_to_wav(src: &Path, dst: &Path, cancel: &AtomicBool, progress: impl Fn(u32)) -> Result<u32, String> {
    let file = File::open(src).map_err(|e| format!("Tidak bisa membuka file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = src.extension().and_then(|e| e.to_str()) { hint.with_extension(ext); }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| "Format audio tidak dikenali / belum didukung (mis. WebM-Opus). Konversi ke mp3/m4a/wav.".to_string())?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("Tidak ada trek audio di file ini.")?;
    let (track_id, params) = (track.id, track.codec_params.clone());
    let total = params.n_frames.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())
        .map_err(|_| "Codec audio belum didukung.".to_string())?;
    let mut writer = hound::WavWriter::create(dst, SPEC).map_err(e2s)?;
    let mut rs: Option<Resampler> = None;
    let (mut done, mut out): (u64, Vec<i16>) = (0, Vec::new());
    let mut last_pct = 0;

    loop {
        if cancel.load(Ordering::Relaxed) { return Err("Dibatalkan.".into()); }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymErr::ResetRequired) => break,
            Err(e) => return Err(e2s(e)),
        };
        if packet.track_id() != track_id { continue; }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                let ch = spec.channels.count().max(1);
                let rs = rs.get_or_insert_with(|| Resampler::new(spec.rate));
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                out.clear();
                for frame in sb.samples().chunks(ch) {
                    rs.push(frame.iter().sum::<f32>() / ch as f32, &mut out);
                }
                for &s in &out { writer.write_sample(s).map_err(e2s)?; }
                done += sb.samples().len() as u64 / ch as u64;
                if total > 0 {
                    let pct = (done * 100 / total).min(100) as u32;
                    if pct != last_pct { last_pct = pct; progress(pct); }
                }
            }
            Err(SymErr::DecodeError(_)) => continue, // lewati frame rusak
            Err(e) => return Err(e2s(e)),
        }
    }
    let n = writer.duration();
    writer.finalize().map_err(e2s)?;
    if n == 0 { return Err("Audio kosong atau tidak bisa dibaca.".into()); }
    Ok(n)
}

/// Baca satu potongan dari WAV 16 kHz mono.
pub fn read_chunk(wav: &Path, start: u32, len: u32) -> Result<Vec<i16>, String> {
    let mut r = hound::WavReader::open(wav).map_err(e2s)?;
    r.seek(start).map_err(e2s)?;
    r.samples::<i16>().take(len as usize).collect::<Result<Vec<_>, _>>().map_err(e2s)
}

pub fn wav_bytes(s: &[i16]) -> Result<Vec<u8>, String> {
    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut cur, SPEC).map_err(e2s)?;
        for &x in s { w.write_sample(x).map_err(e2s)?; }
        w.finalize().map_err(e2s)?;
    }
    Ok(cur.into_inner())
}

// ------------------------------------------------------------------ perekam
struct Sink { rs: Resampler, buf: Vec<i16> }
fn push_frames<T: SizedSample>(sink: &Mutex<Sink>, data: &[T], ch: usize)
where f32: FromSample<T> {
    let mut g = sink.lock().unwrap();
    let Sink { rs, buf } = &mut *g;
    for frame in data.chunks(ch.max(1)) {
        let mut acc = 0.0f32;
        for &x in frame { acc += f32::from_sample(x); }
        rs.push(acc / frame.len().max(1) as f32, buf);
    }
}

fn open_stream(dev: &cpal::Device, cfg: &cpal::SupportedStreamConfig, sink: Arc<Mutex<Sink>>) -> Result<cpal::Stream, String> {
    let ch = cfg.channels() as usize;
    let sc: cpal::StreamConfig = cfg.clone().into();
    let err = |e: cpal::StreamError| eprintln!("stream audio: {e}");
    let s = match cfg.sample_format() {
        SampleFormat::F32 => dev.build_input_stream(&sc, move |d: &[f32], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::I16 => dev.build_input_stream(&sc, move |d: &[i16], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::U16 => dev.build_input_stream(&sc, move |d: &[u16], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::I32 => dev.build_input_stream(&sc, move |d: &[i32], _| push_frames(&sink, d, ch), err, None),
        f => return Err(format!("Format sampel {f:?} belum didukung")),
    }.map_err(e2s)?;
    s.play().map_err(e2s)?;
    Ok(s)
}

pub struct Recorder { stop: Arc<AtomicBool>, handle: JoinHandle<Result<PathBuf, String>> }

impl Recorder {
    /// `system = true` -> ikut merekam suara speaker (Zoom/Meet/Teams) lewat WASAPI loopback.
    pub fn start(path: PathBuf, system: bool) -> Result<Recorder, String> {
        // Android tidak punya perekaman loopback speaker -> selalu mikrofon saja.
        #[cfg(target_os = "android")]
        let system = { let _ = system; false };
        let stop = Arc::new(AtomicBool::new(false));
        let (stop2, (tx, rx)) = (stop.clone(), mpsc::sync_channel::<Result<(), String>>(1));
        let handle = std::thread::spawn(move || {
            // Stream cpal tidak boleh pindah thread -> semuanya hidup di thread ini.
            let setup = || -> Result<_, String> {
                let host = cpal::default_host();
                let mic = host.default_input_device().ok_or("Mikrofon tidak ditemukan.")?;
                let mcfg = mic.default_input_config().map_err(e2s)?;
                let msink = Arc::new(Mutex::new(Sink { rs: Resampler::new(mcfg.sample_rate().0), buf: vec![] }));
                let ms = open_stream(&mic, &mcfg, msink.clone())?;
                let mut sys = None;
                if system {
                    let out = host.default_output_device().ok_or("Perangkat output tidak ditemukan.")?;
                    let ocfg = out.default_output_config().map_err(e2s)?;
                    let ssink = Arc::new(Mutex::new(Sink { rs: Resampler::new(ocfg.sample_rate().0), buf: vec![] }));
                    sys = Some((open_stream(&out, &ocfg, ssink.clone())?, ssink));
                }
                Ok((ms, msink, sys))
            };
            let (ms, msink, sys) = match setup() {
                Ok(v) => { let _ = tx.send(Ok(())); v }
                Err(e) => { let _ = tx.send(Err(e.clone())); return Err(e); }
            };
            let mut w = hound::WavWriter::create(&path, SPEC).map_err(e2s)?;
            let mut backlog: VecDeque<i16> = VecDeque::new();
            loop {
                let quit = stop2.load(Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(200));
                let mic_s = std::mem::take(&mut msink.lock().unwrap().buf);
                if let Some((_, ss)) = &sys {
                    backlog.extend(std::mem::take(&mut ss.lock().unwrap().buf));
                    while backlog.len() > RATE as usize * 2 { backlog.pop_front(); }
                }
                for m in mic_s {
                    let v = m as i32 + backlog.pop_front().unwrap_or(0) as i32; // mic jadi patokan waktu
                    w.write_sample(v.clamp(-32768, 32767) as i16).map_err(e2s)?;
                }
                if quit { break; }
            }
            drop(ms); drop(sys);
            w.finalize().map_err(e2s)?;
            Ok(path)
        });
        rx.recv().map_err(e2s)??;
        Ok(Recorder { stop, handle })
    }

    pub fn stop(self) -> Result<String, String> {
        self.stop.store(true, Ordering::Relaxed);
        let p = self.handle.join().map_err(|_| "Thread perekam error.".to_string())??;
        Ok(p.to_string_lossy().into_owned())
    }
}
