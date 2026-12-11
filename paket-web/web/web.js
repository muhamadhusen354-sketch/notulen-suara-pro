/* Notulen Suara Pro — lapisan versi web (PWA).
   Menggantikan perintah Rust (Tauri) dengan JavaScript, sehingga app.js yang sama
   bisa jalan di browser HP. Hanya mesin Cloud + mikrofon; data disimpan di browser. */
(function () {
'use strict';

// ===== PENGATURAN LISENSI =====
// Kunci publik Ed25519 (32 byte) yang berpasangan dengan tools/private.key
const PUBKEY = [164, 164, 52, 191, 157, 91, 18, 113, 146, 56, 164, 93, 136, 150, 227, 184, 49, 222, 158, 49, 44, 51, 159, 180, 152, 255, 128, 117, 196, 120, 83, 72];
const TRIAL_DAYS = 7;

const TEMPLATES = [
  { id: 'umum', nama: 'Umum / Korporat' },
  { id: 'konstruksi', nama: 'Konstruksi / Teknik Sipil' },
  { id: 'kesehatan', nama: 'Kesehatan' },
  { id: 'pendidikan', nama: 'Pendidikan' },
  { id: 'bisnis', nama: 'Bisnis / Keuangan' },
];
const FALLBACK_PROMPT = 'Anda adalah notulis profesional. Susun notulen rapat dalam Bahasa Indonesia baku berformat Markdown ' +
  '(judul, peserta, agenda, pembahasan, keputusan, tindak lanjut beserta penanggung jawab dan tenggat). ' +
  'Jangan mengarang fakta; tulis "perlu konfirmasi" bila data tidak jelas.';

const PROVIDER_BASE = { openai: 'https://api.openai.com/v1', groq: 'https://api.groq.com/openai/v1' };
const GEMINI = 'https://generativelanguage.googleapis.com/v1beta';
const CHUNK_SEC = 600, RATE = 16000, DIRECT_MAX = 24e6;
const DIRECT_EXT = new Set(['flac', 'mp3', 'mp4', 'mpeg', 'mpga', 'm4a', 'ogg', 'wav', 'webm']);

// =====================================================================  FUNGSI MURNI (diuji di Node)
function sttPrompt(glossary) {
  let s = 'Istilah yang sering muncul dalam rapat: ';
  for (const t of String(glossary || '').split('\n').map(x => x.trim()).filter(l => l && !l.startsWith('#'))) {
    if (s.length + t.length + 2 > 600) break;
    s += t + ', ';
  }
  return s.replace(/(, )+$/, '');
}

function cleanRepeats(text) {
  const out = []; let last = '';
  for (const line of text.split('\n')) {
    const key = Array.from(line).map(c => /[\p{L}\p{N}]/u.test(c) ? c.replace(/[A-Z]/, x => x.toLowerCase()) : ' ').join('').split(/\s+/).filter(Boolean).join(' ');
    if (key && key === last) continue;
    out.push(line);
    if (key) last = key;
  }
  return out.join('\n');
}

function buildPrompt(s, meta, transcript, defaultPrompt) {
  const base = (s.prompt || '').trim() ? s.prompt : (defaultPrompt || FALLBACK_PROMPT);
  const gl = String(s.glossary || '').split('\n').map(x => x.trim()).filter(l => l && !l.startsWith('#')).map(l => `- ${l}\n`).join('');
  let m = Object.entries(meta || {}).filter(([, v]) => typeof v === 'string' && v.trim()).map(([k, v]) => `${k}: ${v}\n`).join('');
  if (!m) m = "(tidak diisi, tulis 'perlu konfirmasi')\n";
  return `${base}\n\nGLOSARIUM ISTILAH (acuan ejaan istilah):\n${gl}\n=====\nDATA RAPAT:\n${m}\nTRANSKRIP RAPAT:\n${transcript.trim()}`;
}

// ---------- ZIP tanpa kompresi (cukup untuk .docx)
const CRC_T = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
function crc32(b) { let c = 0xFFFFFFFF; for (let i = 0; i < b.length; i++) c = CRC_T[(c ^ b[i]) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; }
function zipStore(files) {
  const enc = new TextEncoder(), now = new Date();
  const dt = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  const tm = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const parts = [], cd = []; let off = 0;
  for (const [name, text] of files) {
    const nb = enc.encode(name), data = enc.encode(text), crc = crc32(data);
    const lh = new DataView(new ArrayBuffer(30));
    lh.setUint32(0, 0x04034b50, true); lh.setUint16(4, 20, true); lh.setUint16(6, 0x0800, true); lh.setUint16(8, 0, true);
    lh.setUint16(10, tm, true); lh.setUint16(12, dt, true); lh.setUint32(14, crc, true);
    lh.setUint32(18, data.length, true); lh.setUint32(22, data.length, true); lh.setUint16(26, nb.length, true); lh.setUint16(28, 0, true);
    parts.push(new Uint8Array(lh.buffer), nb, data);
    const ch = new DataView(new ArrayBuffer(46));
    ch.setUint32(0, 0x02014b50, true); ch.setUint16(4, 20, true); ch.setUint16(6, 20, true); ch.setUint16(8, 0x0800, true); ch.setUint16(10, 0, true);
    ch.setUint16(12, tm, true); ch.setUint16(14, dt, true); ch.setUint32(16, crc, true);
    ch.setUint32(20, data.length, true); ch.setUint32(24, data.length, true); ch.setUint16(28, nb.length, true);
    ch.setUint32(42, off, true);
    cd.push(new Uint8Array(ch.buffer), nb);
    off += 30 + nb.length + data.length;
  }
  const cdSize = cd.reduce((a, p) => a + p.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true); end.setUint16(8, files.length, true); end.setUint16(10, files.length, true);
  end.setUint32(12, cdSize, true); end.setUint32(16, off, true);
  const all = [...parts, ...cd, new Uint8Array(end.buffer)];
  const out = new Uint8Array(all.reduce((a, p) => a + p.length, 0)); let o = 0;
  for (const p of all) { out.set(p, o); o += p.length; }
  return out;
}

// ---------- DOCX (port dari docx.rs)
const xesc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
function dRuns(text, boldAll, size) {
  let out = '';
  text.split('**').forEach((part, i) => {
    if (!part) return;
    const b = boldAll || i % 2 === 1 ? '<w:b/>' : '';
    const sz = size ? `<w:sz w:val="${size}"/>` : '';
    out += `<w:r><w:rPr>${b}${sz}</w:rPr><w:t xml:space="preserve">${xesc(part)}</w:t></w:r>`;
  });
  return out;
}
const dPara = (inner, ppr) => `<w:p><w:pPr>${ppr}</w:pPr>${inner}</w:p>`;
function dTable(rows) {
  const cols = Math.max(1, ...rows.map(r => r.length)), w = Math.floor(9638 / cols);
  const b = n => `<w:${n} w:val="single" w:sz="4" w:space="0" w:color="808080"/>`;
  let x = `<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>${['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map(b).join('')}</w:tblBorders></w:tblPr><w:tblGrid>`;
  x += `<w:gridCol w:w="${w}"/>`.repeat(cols) + '</w:tblGrid>';
  rows.forEach((r, i) => {
    x += '<w:tr>';
    for (let c = 0; c < cols; c++) {
      const shade = i === 0 ? '<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/>' : '';
      x += `<w:tc><w:tcPr><w:tcW w:w="${w}" w:type="dxa"/>${shade}</w:tcPr>${dPara(dRuns(r[c] || '', i === 0, 20), '')}</w:tc>`;
    }
    x += '</w:tr>';
  });
  return x + '</w:tbl><w:p/>';
}
const isSep = cells => cells.every(c => c && /^[-:]+$/.test(c));
const rowCells = s => s.replace(/^\|+|\|+$/g, '').split('|').map(c => c.trim());
function markdownToDocx(md) {
  let body = ''; let tbl = [];
  for (const line of md.split('\n')) {
    const s = line.trim();
    if (s.startsWith('|')) { const cells = rowCells(s); if (isSep(cells)) continue; tbl.push(cells); continue; }
    if (tbl.length) { body += dTable(tbl); tbl = []; }
    if (!s) continue;
    let t;
    if (s.startsWith('# ')) body += dPara(dRuns(s.slice(2), true, 32), '<w:spacing w:after="200"/><w:jc w:val="center"/>');
    else if (s.startsWith('## ')) body += dPara(dRuns(s.slice(3), true, 26), '<w:keepNext/><w:spacing w:before="240" w:after="80"/>');
    else if (s.startsWith('- ') || s.startsWith('* ')) body += dPara(dRuns('• ' + s.slice(2), false, null), '<w:ind w:left="360" w:hanging="240"/>');
    else body += dPara(dRuns(s, false, null), '<w:spacing w:after="80"/>');
  }
  if (tbl.length) body += dTable(tbl);
  const ns = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', hd = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
  const doc = `${hd}<w:document ${ns}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>`;
  const styles = `${hd}<w:styles ${ns}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:lang w:val="id-ID"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>`;
  const ct = `${hd}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>`;
  const rels = `${hd}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>`;
  const drels = `${hd}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>`;
  return zipStore([['[Content_Types].xml', ct], ['_rels/.rels', rels], ['word/document.xml', doc], ['word/_rels/document.xml.rels', drels], ['word/styles.xml', styles]]);
}

// ---------- PDF (port dari pdf.rs)
const PW = 595.28, PH = 841.89, MG = 56.7;
function pdfText(s) {
  let o = '';
  for (const ch of s) {
    const cp = ch.codePointAt(0); let m;
    if (cp === 0x2018 || cp === 0x2019 || cp === 0x02BC) m = 0x27;
    else if (cp === 0x201C || cp === 0x201D) m = 0x22;
    else if (cp === 0x2013 || cp === 0x2014 || cp === 0x2022) m = 0x2D;
    else if (cp === 0x2026) m = 0x2E;
    else if (cp === 0x2265) m = 0x3E;
    else if (cp === 0x2264) m = 0x3C;
    else if (cp === 0xA0 || cp < 0x20) m = 0x20;
    else if (cp < 0x80) m = cp;
    else if (cp >= 0xA1 && cp <= 0xFF) m = cp;
    else m = 0x3F;
    if (m === 0x28 || m === 0x29 || m === 0x5C) o += '\\';
    o += String.fromCharCode(m);
  }
  return o;
}
function pWrap(text, size, avail, bold) {
  const maxc = Math.max(8, Math.floor(avail / (size * (bold ? 0.55 : 0.5))));
  const out = []; let cur = '';
  const cut = word => { const ch = Array.from(word); while (ch.length > maxc) out.push(ch.splice(0, maxc).join('')); return ch.join(''); };
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const wl = Array.from(word).length;
    if (cur === '') cur = wl > maxc ? cut(word) : word;
    else if (Array.from(cur).length + 1 + wl <= maxc) cur += ' ' + word;
    else { out.push(cur); cur = wl > maxc ? cut(word) : word; }
  }
  if (cur !== '' || out.length === 0) out.push(cur);
  return out;
}
function pLayout(md) {
  const out = []; let tbl = [];
  const flush = () => {
    if (!tbl.length) return;
    tbl.forEach((r, i) => out.push({ size: 9, bold: i === 0, indent: 8, text: r.join('  |  ') }));
    out.push({ size: 6, bold: false, indent: 0, text: '' }); tbl = [];
  };
  for (const raw of md.split('\n')) {
    const s = raw.trim();
    if (s.startsWith('|')) { const cells = rowCells(s); if (isSep(cells)) continue; tbl.push(cells); continue; }
    flush();
    if (!s) { out.push({ size: 6, bold: false, indent: 0, text: '' }); continue; }
    if (s.startsWith('# ')) out.push({ size: 17, bold: true, indent: 0, text: s.slice(2) });
    else if (s.startsWith('## ')) out.push({ size: 12.5, bold: true, indent: 0, text: s.slice(3) });
    else if (s.startsWith('- ') || s.startsWith('* ')) out.push({ size: 10, bold: false, indent: 14, text: '- ' + s.slice(2) });
    else out.push({ size: 10, bold: false, indent: 0, text: s });
  }
  flush();
  return out;
}
function pPaginate(lines) {
  const avail = PW - 2 * MG, pages = []; let cur = '', y = PH - MG;
  for (const ln of lines) {
    const lh = ln.size * 1.4;
    for (const w of pWrap(ln.text, ln.size, avail - ln.indent, ln.bold)) {
      if (y - lh < MG) { pages.push(cur); cur = ''; y = PH - MG; }
      y -= lh;
      cur += `BT /${ln.bold ? 'F2' : 'F1'} ${ln.size.toFixed(1)} Tf 1 0 0 1 ${(MG + ln.indent).toFixed(2)} ${y.toFixed(2)} Tm (${pdfText(w)}) Tj ET\n`;
    }
  }
  if (cur !== '' || pages.length === 0) pages.push(cur);
  return pages;
}
function markdownToPdf(md) {
  const pages = pPaginate(pLayout(md)), n = pages.length, objs = [];
  objs.push('<< /Type /Catalog /Pages 2 0 R >>');
  objs.push(`<< /Type /Pages /Kids [ ${pages.map((_, p) => `${5 + 2 * p} 0 R`).join(' ')} ] /Count ${n} >>`);
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>');
  pages.forEach((st, p) => {
    objs.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${PW.toFixed(2)} ${PH.toFixed(2)}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${6 + 2 * p} 0 R >>`);
    objs.push(`<< /Length ${st.length} >>\nstream\n${st}\nendstream`);
  });
  let pdf = '%PDF-1.4\n%\xE2\xE3\xCF\xD3\n'; const off = [0];
  objs.forEach((o, i) => { off[i + 1] = pdf.length; pdf += `${i + 1} 0 obj\n${o}\nendobj\n`; });
  const xref = pdf.length;
  pdf += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  for (let i = 1; i <= objs.length; i++) pdf += `${String(off[i]).padStart(10, '0')} 00000 n \n`;
  pdf += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF`;
  const bytes = new Uint8Array(pdf.length);
  for (let i = 0; i < pdf.length; i++) bytes[i] = pdf.charCodeAt(i) & 255;
  return bytes;
}

const pure = { sttPrompt, cleanRepeats, buildPrompt, markdownToDocx, markdownToPdf, zipStore, crc32 };
if (typeof module !== 'undefined' && module.exports) module.exports = pure;
if (typeof window === 'undefined') return;

// =====================================================================  BAGIAN BROWSER
const ls = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { throw 'Penyimpanan browser penuh atau dimatikan.'; } },
  del(k) { try { localStorage.removeItem(k); } catch { /* abaikan */ } },
};
const nowS = () => Math.floor(Date.now() / 1000);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const J = (k, d) => { try { const v = JSON.parse(ls.get(k)); return v == null ? d : v; } catch { return d; } };

const L = {};
const emit = (n, payload) => (L[n] || []).forEach(f => { try { f({ payload }); } catch { /* abaikan */ } });
const progress = (pct, msg) => emit('progress', { pct, msg });

function download(name, data, type) {
  const a = document.createElement('a');
  a.href = data instanceof Blob ? URL.createObjectURL(data) : URL.createObjectURL(new Blob([data], { type }));
  a.download = name; a.style.display = 'none';
  document.body.appendChild(a); a.click();
  setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 5000);
}

// ---------- template
const tplCache = {};
async function getTemplate(id) {
  if (!TEMPLATES.some(t => t.id === id)) id = 'umum';
  if (tplCache[id]) return tplCache[id];
  const get = async p => { const r = await fetch(p); if (!r.ok) throw new Error(p); return r.text(); };
  try {
    const [prompt, glossary] = await Promise.all([get(`resources/templates/${id}.txt`), get(`resources/glosarium/${id}.txt`)]);
    return (tplCache[id] = { prompt, glossary });
  } catch { return { prompt: FALLBACK_PROMPT, glossary: '' }; }
}

// ---------- pengaturan & API key
const DEF = { engine: 'cloud', stt_provider: 'groq', stt_model: 'whisper-large-v3', llm_provider: 'gemini', llm_model: 'gemini-flash-latest', local_model: 'turbo', template: 'umum', glossary: '', prompt: '' };
async function getSettings() {
  const s = Object.assign({}, DEF, J('nsp_settings', {}));
  s.engine = 'cloud';
  if (!s.glossary || !s.prompt) { const t = await getTemplate(s.template); if (!s.glossary) s.glossary = t.glossary; if (!s.prompt) s.prompt = t.prompt; }
  return s;
}
const getKey = p => { const k = ls.get('nsp_key_' + p); return k && k.trim() ? k : null; };

// ---------- lisensi
function licLoad() {
  const l = J('nsp_lic', {}); let dirty = false;
  if (!l.first_run) { l.first_run = nowS(); dirty = true; }
  if (!l.machine) { l.machine = Array.from(crypto.getRandomValues(new Uint8Array(8))).map(b => b.toString(16).padStart(2, '0')).join('').toUpperCase(); dirty = true; }
  if (l.key == null) { l.key = ''; dirty = true; }
  if (dirty) ls.set('nsp_lic', JSON.stringify(l));
  return l;
}
const b64u = s => { s = s.replace(/-/g, '+').replace(/_/g, '/'); while (s.length % 4) s += '='; return Uint8Array.from(atob(s), c => c.charCodeAt(0)); };
async function verifyKey(key, machine) {
  if (PUBKEY.length !== 32) throw 'Lisensi tidak aktif di versi web.';
  const p = key.trim().split('.');
  if (p.length !== 3 || p[0] !== 'NSP1') throw 'Format kode lisensi tidak valid.';
  let msg, sig; try { msg = b64u(p[1]); sig = b64u(p[2]); } catch { throw 'Kode lisensi rusak.'; }
  let ok = false;
  try {
    const pk = await crypto.subtle.importKey('raw', new Uint8Array(PUBKEY), { name: 'Ed25519' }, false, ['verify']);
    ok = await crypto.subtle.verify({ name: 'Ed25519' }, pk, sig, msg);
  } catch { throw 'Browser ini belum mendukung verifikasi lisensi. Perbarui browser Anda.'; }
  if (!ok) throw 'Tanda tangan lisensi tidak cocok.';
  let pl; try { pl = JSON.parse(new TextDecoder().decode(msg)); } catch { throw 'Isi lisensi rusak.'; }
  if (pl.machine && pl.machine !== machine) throw 'Lisensi ini untuk perangkat lain.';
  if (pl.exp && pl.exp < nowS()) throw 'Lisensi sudah kedaluwarsa.';
  return pl;
}
async function licStatus() {
  const l = licLoad();
  const left = Math.max(0, Math.trunc(((l.first_run + TRIAL_DAYS * 86400) - nowS() + 86399) / 86400));
  if (PUBKEY.length !== 32) return { web: true, licensed: true, name: '', plan: 'web', exp: 0, trial_days_left: TRIAL_DAYS, machine: l.machine };
  try { const p = await verifyKey(l.key, l.machine); return { licensed: true, name: p.name, plan: p.plan, exp: p.exp, trial_days_left: left, machine: l.machine }; }
  catch { return { licensed: false, name: '', plan: '', exp: 0, trial_days_left: left, machine: l.machine }; }
}
async function ensureLic() {
  const s = await licStatus();
  if (!(s.licensed || s.trial_days_left > 0)) throw 'Masa percobaan habis. Masukkan kode lisensi di Pengaturan > Lisensi.';
}

// ---------- file & perekaman
const FILES = new Map();
const regFile = (f, name) => { const tok = (name || f.name).replace(/[\\/]/g, '_'); FILES.set(tok, { file: f }); return tok; };
let rec = null, busy = false, cancelFlag = false, curCtl = null;

// ---------- Fast Live Chunk Streamer (Anti-Lag, Single-Flight, Auto-Detect)
let liveStreamer = null;

const HALLUCINATIONS = new Set([
  'terima kasih', 'terima kasih.', 'terima kasih!', 'terima kasih banyak.',
  'terima kasih sudah menonton', 'terima kasih telah menonton.',
  'thank you', 'thank you.', 'thank you!', 'thank you very much.',
  'thanks for watching', 'thanks for watching.',
  'subtitle by', 'subtitles by', 'you', 'subtitles by the amara.org community',
  '[blank_audio]', '(blank_audio)', 'blank_audio'
]);

function isHallucination(txt) {
  if (!txt) return true;
  const norm = txt.toLowerCase().trim().replace(/[.,!?;:\"'()\[\]]/g, '');
  if (!norm || norm.length <= 1) return true;
  if (HALLUCINATIONS.has(norm)) return true;
  for (const h of HALLUCINATIONS) {
    if (norm === h || norm === h.replace(/[.,!?;:\"'()\[\]]/g, '')) return true;
  }
  return false;
}

function stopLiveStreamer() {
  if (!liveStreamer) return;
  const ls = liveStreamer;
  liveStreamer = null;
  ls.active = false;
  if (ls.timer) { clearTimeout(ls.timer); ls.timer = null; }
  if (ls.vadTimer) { clearInterval(ls.vadTimer); ls.vadTimer = null; }
  if (ls.curMr) {
    try { ls.curMr.stop(); } catch (_) {}
    ls.curMr = null;
  }
  if (ls.audioCtx) {
    try { ls.audioCtx.close(); } catch (_) {}
    ls.audioCtx = null;
  }
  if (ls.curCtl) {
    try { ls.curCtl.abort(); } catch (_) {}
    ls.curCtl = null;
  }
  ls.inFlight = false;
}

function pauseLiveStreamer() {
  if (liveStreamer) {
    liveStreamer.paused = true;
    if (liveStreamer.curMr && liveStreamer.curMr.state === 'recording') {
      try { liveStreamer.curMr.pause(); } catch (_) {}
    }
  }
}

function resumeLiveStreamer() {
  if (liveStreamer) {
    liveStreamer.paused = false;
    if (liveStreamer.curMr && liveStreamer.curMr.state === 'paused') {
      try { liveStreamer.curMr.resume(); } catch (_) {}
    }
  }
}

function setLiveStreamer(enabled) {
  if (!enabled) {
    stopLiveStreamer();
  } else {
    if (rec && rec.stream && (!liveStreamer || !liveStreamer.active)) {
      startLiveStreamer(rec.stream, Boolean(rec.isSystem));
    }
  }
}

function startLiveStreamer(stream, isSystem) {
  stopLiveStreamer();
  if (!stream) return;

  const mime = ['audio/webm;codecs=opus', 'audio/webm', 'audio/mp4', 'audio/ogg;codecs=opus'].find(m => MediaRecorder.isTypeSupported(m)) || '';
  const CHUNK_MS = 3800;   // Interval rolling chunk 3.8 detik
  const TIMEOUT_MS = 5000; // Batas toleransi 5 detik untuk drop-lag

  let audioCtx = null;
  let analyser = null;
  let dataArray = null;
  let speechDetected = false;

  try {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (AC) {
      audioCtx = new AC();
      const src = audioCtx.createMediaStreamSource(stream);
      analyser = audioCtx.createAnalyser();
      analyser.fftSize = 512;
      src.connect(analyser);
      dataArray = new Uint8Array(analyser.frequencyBinCount);
    }
  } catch (_) {}

  const ls = {
    active: true,
    paused: false,
    curMr: null,
    timer: null,
    vadTimer: null,
    audioCtx,
    inFlight: false,
    curCtl: null,
    flightStartTime: 0
  };
  liveStreamer = ls;

  // Pantau energi frekuensi suara setiap 150ms
  if (analyser && dataArray) {
    ls.vadTimer = setInterval(() => {
      if (!ls.active || ls.paused) return;
      analyser.getByteFrequencyData(dataArray);
      let sum = 0;
      for (let i = 0; i < dataArray.length; i++) sum += dataArray[i];
      const avg = sum / dataArray.length;
      if (avg > 12) {
        speechDetected = true;
      }
    }, 150);
  } else {
    speechDetected = true;
  }

  const sendChunk = async (blob) => {
    if (!ls.active) return;
    const now = Date.now();

    // Mekanisme Anti-Lag / Drop-Lag
    if (ls.inFlight) {
      const elapsed = now - ls.flightStartTime;
      if (elapsed >= TIMEOUT_MS) {
        // Request sebelumnya tersendat > 5 detik: putus dan lewati request lama!
        if (ls.curCtl) {
          try { ls.curCtl.abort(); } catch (_) {}
          ls.curCtl = null;
        }
        ls.inFlight = false;
        // Langsung melompat ke potongan suara terkini detik ini
      } else {
        // Masih dalam toleransi waktu wajar: abaikan chunk ini agar tidak menumpuk antrean
        return;
      }
    }

    const s = await getSettings().catch(() => null);
    if (!s) return;
    const provider = s.stt_provider || 'groq';
    const key = getKey(provider);
    if (!key) return;

    const base = PROVIDER_BASE[provider] || PROVIDER_BASE.groq;
    const ext = /mp4/.test(mime) ? 'mp4' : /ogg/.test(mime) ? 'ogg' : 'webm';
    const fd = new FormData();
    fd.append('file', blob, `live_chunk.${ext}`);
    fd.append('model', s.stt_model || 'whisper-large-v3');
    // Multilingual auto-detect: tidak mengunci bahasa 'id' sehingga Whisper otomatis mengenali Bahasa Inggris, Indonesia, dll
    if (s.language && s.language !== 'auto') {
      fd.append('language', s.language);
    }
    fd.append('response_format', 'text');
    fd.append('temperature', '0');

    ls.inFlight = true;
    ls.flightStartTime = Date.now();
    const ctl = ls.curCtl = new AbortController();
    const to = setTimeout(() => {
      try { ctl.abort(); } catch (_) {}
    }, TIMEOUT_MS);

    try {
      const resp = await fetch(`${base}/audio/transcriptions`, {
        method: 'POST',
        headers: { Authorization: 'Bearer ' + key },
        body: fd,
        signal: ctl.signal
      });
      clearTimeout(to);
      if (resp.ok) {
        let txt = (await resp.text()).trim();
        if (txt && !isHallucination(txt)) {
          emit('live_chunk', { text: txt, time: Date.now() });
        }
      }
    } catch (_) {
      // Abaikan error / abort agar siklus berikutnya tetap berjalan mulus
    } finally {
      clearTimeout(to);
      if (ls.curCtl === ctl) {
        ls.curCtl = null;
        ls.inFlight = false;
      }
    }
  };

  const cycle = () => {
    if (!ls.active) return;
    if (ls.paused) {
      ls.timer = setTimeout(cycle, 1000);
      return;
    }

    speechDetected = !analyser;
    let mr;
    try {
      mr = new MediaRecorder(stream, Object.assign(mime ? { mimeType: mime } : {}, { audioBitsPerSecond: 32000 }));
    } catch (_) {
      return;
    }

    const chunks = [];
    mr.ondataavailable = e => {
      if (e.data && e.data.size) chunks.push(e.data);
    };

    mr.onstop = () => {
      if (chunks.length && speechDetected && ls.active) {
        const chunkBlob = new Blob(chunks, { type: mr.mimeType || mime });
        if (chunkBlob.size > 2000) {
          sendChunk(chunkBlob);
        }
      }
      if (ls.active) {
        cycle();
      }
    };

    mr.start();
    ls.curMr = mr;
    ls.timer = setTimeout(() => {
      if (mr && mr.state === 'recording') {
        try { mr.stop(); } catch (_) {}
      }
    }, CHUNK_MS);
  };

  cycle();
}

function pickFile() {
  return new Promise(resolve => {
    const i = document.createElement('input'); i.type = 'file';
    i.accept = 'audio/*,video/*,.mp3,.m4a,.mp4,.wav,.flac,.ogg,.mkv,.aac,.webm';
    i.onchange = () => resolve(i.files && i.files[0] ? regFile(i.files[0]) : null);
    i.addEventListener('cancel', () => resolve(null));
    i.click();
  });
}
window.addEventListener('dragover', e => e.preventDefault());

async function startRecording(system, liveEnabled = true) {
  await ensureLic();
  if (rec) throw 'Perekaman sudah berjalan.';
  if (!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia && window.MediaRecorder))
    throw 'Browser ini tidak mendukung perekaman. Pakai Chrome/Safari terbaru, atau pilih file audio.';
  let stream;
  const tracksToStop = [];
  if (system) {
    if (!navigator.mediaDevices.getDisplayMedia) {
      throw 'Browser ini tidak mendukung perekaman layar/audio sistem. Gunakan Google Chrome atau Microsoft Edge di Laptop/PC.';
    }
    let displayStream;
    try {
      displayStream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: true });
    } catch (e) {
      throw 'Perekaman rapat online dibatalkan atau izin tidak diberikan.';
    }
    const audioTracks = displayStream.getAudioTracks();
    if (!audioTracks.length) {
      displayStream.getTracks().forEach(t => t.stop());
      throw 'Audio sistem tidak terdeteksi! Saat jendela pop-up muncul, pastikan Anda MENCENTANG kotak "Bagikan audio sistem" (Share system audio).';
    }
    tracksToStop.push(...displayStream.getTracks());

    // Campurkan suara mikrofon laptop pengguna agar suara Anda juga terekam bersama rapat online
    let micStream = null;
    try {
      micStream = await navigator.mediaDevices.getUserMedia({ audio: true });
      tracksToStop.push(...micStream.getTracks());
    } catch { /* jika mic tidak diizinkan, rekam audio sistem saja */ }

    if (micStream && micStream.getAudioTracks().length) {
      try {
        const AC = window.AudioContext || window.webkitAudioContext;
        const ctx = new AC();
        const dest = ctx.createMediaStreamDestination();
        const sysSource = ctx.createMediaStreamSource(displayStream);
        const micSource = ctx.createMediaStreamSource(micStream);
        sysSource.connect(dest);
        micSource.connect(dest);
        stream = dest.stream;
      } catch {
        stream = displayStream;
      }
    } else {
      stream = displayStream;
    }
  } else {
    try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); }
    catch (e) { throw e && e.name === 'NotFoundError' ? 'Mikrofon tidak ditemukan.' : 'Izin mikrofon ditolak. Izinkan mikrofon untuk situs ini di pengaturan browser.'; }
    tracksToStop.push(...stream.getTracks());
  }

  const mime = ['audio/webm;codecs=opus', 'audio/webm', 'audio/mp4', 'audio/ogg;codecs=opus'].find(m => MediaRecorder.isTypeSupported(m)) || '';
  const r = { stream, tracksToStop, mime, segs: [], active: true, paused: false, cur: null, timer: null, done: null, wl: null };
  const seg = () => {
    const mr = new MediaRecorder(stream, Object.assign(mime ? { mimeType: mime } : {}, { audioBitsPerSecond: 32000 }));
    const ch = [];
    mr.ondataavailable = e => { if (e.data && e.data.size) ch.push(e.data); };
    mr.onstop = () => { if (ch.length) r.segs.push(new Blob(ch, { type: mr.mimeType || mime })); if (r.active) seg(); else r.done(); };
    mr.start(); r.cur = mr;
    r.timer = setTimeout(() => { try { mr.stop(); } catch { /* abaikan */ } }, CHUNK_SEC * 1000);
  };
  r.finished = new Promise(res => { r.done = res; });
  seg();
  try { if (navigator.wakeLock) r.wl = await navigator.wakeLock.request('screen'); } catch { /* abaikan */ }
  rec = r;
  rec.isSystem = Boolean(system);
  if (liveEnabled !== false) {
    startLiveStreamer(stream, Boolean(system));
  }
}
async function pauseRecording() {
  const r = rec; if (!r) throw 'Tidak sedang merekam.';
  if (r.paused) return;
  r.paused = true;
  pauseLiveStreamer();
  if (r.timer) { clearTimeout(r.timer); r.timer = null; }
  if (r.cur && r.cur.state === 'recording') {
    try { r.cur.pause(); } catch { /* abaikan */ }
  }
}
async function resumeRecording() {
  const r = rec; if (!r) throw 'Tidak sedang merekam.';
  if (!r.paused) return;
  r.paused = false;
  resumeLiveStreamer();
  if (r.cur && r.cur.state === 'paused') {
    try { r.cur.resume(); } catch { /* abaikan */ }
  }
  r.timer = setTimeout(() => { try { r.cur.stop(); } catch { /* abaikan */ } }, CHUNK_SEC * 1000);
}
async function stopRecording() {
  const r = rec; if (!r) throw 'Tidak sedang merekam.';
  rec = null; r.active = false; r.paused = false; clearTimeout(r.timer);
  stopLiveStreamer();
  try { r.cur.stop(); } catch { r.done(); }
  await r.finished;
  if (r.tracksToStop && r.tracksToStop.length) {
    r.tracksToStop.forEach(t => { try { t.stop(); } catch { /* abaikan */ } });
  } else {
    r.stream.getTracks().forEach(t => { try { t.stop(); } catch { /* abaikan */ } });
  }
  try { if (r.wl) r.wl.release(); } catch { /* abaikan */ }
  if (!r.segs.length) throw 'Rekaman kosong. Coba lagi.';
  const ext = /mp4/.test(r.mime) ? 'mp4' : /ogg/.test(r.mime) ? 'ogg' : 'webm';
  const d = new Date(), p = n => String(n).padStart(2, '0');
  const name = `rapat_${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}_${p(d.getHours())}-${p(d.getMinutes())}.${ext}`;
  FILES.set(name, { segments: r.segs, ext });
  return name;
}
function downloadAudio(path) {
  const f = FILES.get(path);
  if (!f) throw 'File audio tidak ditemukan.';
  if (f.segments) {
    const ext = f.ext || 'webm';
    const blob = new Blob(f.segments, { type: 'audio/' + ext });
    download(path, blob, blob.type);
  } else if (f.file) {
    download(f.file.name || path, f.file, f.file.type || 'audio/wav');
  }
}

// ---------- audio -> potongan WAV (untuk file besar / format tak didukung API)
function wavBlob(i16) {
  const h = new DataView(new ArrayBuffer(44)), n = i16.length * 2, w = (o, s) => { for (let k = 0; k < s.length; k++) h.setUint8(o + k, s.charCodeAt(k)); };
  w(0, 'RIFF'); h.setUint32(4, 36 + n, true); w(8, 'WAVE'); w(12, 'fmt '); h.setUint32(16, 16, true); h.setUint16(20, 1, true); h.setUint16(22, 1, true);
  h.setUint32(24, RATE, true); h.setUint32(28, RATE * 2, true); h.setUint16(32, 2, true); h.setUint16(34, 16, true); w(36, 'data'); h.setUint32(40, n, true);
  return new Blob([h, i16], { type: 'audio/wav' });
}
async function decodeToParts(buf) {
  progress(3, 'Membaca & mengonversi audio…');
  const AC = window.AudioContext || window.webkitAudioContext;
  if (!AC) throw 'Browser ini tidak bisa mengonversi audio. Pakai file mp3/m4a di bawah 24 MB.';
  const ctx = new AC(); let ab;
  try { ab = await new Promise((ok, no) => ctx.decodeAudioData(buf, ok, no)); }
  catch { throw 'Format audio tidak dikenali / file terlalu besar untuk browser. Pakai file mp3/m4a di bawah 24 MB, atau rekam langsung di aplikasi.'; }
  finally { try { ctx.close(); } catch { /* abaikan */ } }
  const chs = []; for (let c = 0; c < ab.numberOfChannels; c++) chs.push(ab.getChannelData(c));
  const step = ab.sampleRate / RATE, total = Math.floor(ab.length / step), per = CHUNK_SEC * RATE, parts = [];
  for (let st = 0, k = 0; st < total; st += per, k++) {
    if (cancelFlag) throw 'Dibatalkan.';
    const len = Math.min(per, total - st), out = new Int16Array(len); let e = 0;
    for (let i = 0; i < len; i++) {
      const a = Math.floor((st + i) * step), b = Math.max(a + 1, Math.floor((st + i + 1) * step)); let sum = 0, cnt = 0;
      for (let j = a; j < b && j < ab.length; j++) { let v = 0; for (let c = 0; c < chs.length; c++) v += chs[c][j]; sum += v / chs.length; cnt++; }
      const x = cnt ? Math.max(-1, Math.min(1, sum / cnt)) : 0; out[i] = x * 32767; e += out[i] * out[i];
    }
    if (Math.sqrt(e / len) < 25) continue; // senyap: lewati
    parts.push({ blob: wavBlob(out), name: `rapat_${k + 1}.wav` });
    progress(3 + Math.min(11, Math.floor(12 * st / total)), 'Membaca & mengonversi audio…');
  }
  return parts;
}

async function prepareParts(entry) {
  if (entry.segments) return entry.segments.map((b, i) => ({ blob: b, name: `rapat_${i + 1}.${entry.ext}` }));
  const f = entry.file, ext = (f.name.split('.').pop() || '').toLowerCase();
  if (DIRECT_EXT.has(ext) && f.size <= DIRECT_MAX) return [{ blob: f, name: f.name }];
  return decodeToParts(await f.arrayBuffer());
}

// ---------- transkripsi cloud
async function sttPart(base, key, s, prompt, part) {
  let last = '';
  for (let a = 0; a < 4; a++) {
    if (cancelFlag) throw 'Dibatalkan.';
    const fd = new FormData();
    fd.append('file', part.blob, part.name); fd.append('model', s.stt_model);
    if (s.language && s.language !== 'auto') {
      fd.append('language', s.language);
    }
    fd.append('response_format', 'text'); fd.append('temperature', '0'); if (prompt) fd.append('prompt', prompt);
    const ctl = curCtl = new AbortController(), to = setTimeout(() => ctl.abort(), 300000);
    try {
      const r = await fetch(`${base}/audio/transcriptions`, { method: 'POST', headers: { Authorization: 'Bearer ' + key }, body: fd, signal: ctl.signal });
      clearTimeout(to);
      if (r.ok) return (await r.text()).trim();
      last = `${r.status}: ${(await r.text()).slice(0, 300)}`;
      if (r.status !== 429 && r.status < 500) throw { fatal: `API menolak (${last})` };
    } catch (e) {
      clearTimeout(to);
      if (e && e.fatal) throw e.fatal;
      if (cancelFlag) throw 'Dibatalkan.';
      last = e && e.name === 'AbortError' ? 'waktu habis' : `${(e && e.message) || e} (periksa koneksi internet)`;
    }
    await sleep(3000 * (a + 1));
  }
  throw `Gagal setelah 4 percobaan: ${last}`;
}
async function transcribe(path) {
  await ensureLic();
  if (busy) throw 'Masih ada proses berjalan.';
  const s = await getSettings(), key = getKey(s.stt_provider);
  if (!key) throw `API key ${s.stt_provider} belum diisi (Pengaturan).`;
  const entry = FILES.get(path);
  if (!entry) throw 'File tidak ditemukan. Pilih file atau rekam ulang.';
  busy = true; cancelFlag = false;
  try {
    progress(1, 'Menyiapkan audio…');
    const parts = await prepareParts(entry), base = PROVIDER_BASE[s.stt_provider] || PROVIDER_BASE.groq, prompt = sttPrompt(s.glossary), texts = [];
    if (!parts.length) throw 'Audio kosong atau hanya berisi keheningan.';
    for (let i = 0; i < parts.length; i++) {
      progress(15 + Math.floor(i * 85 / parts.length), `Cloud: potongan ${i + 1} dari ${parts.length}…`);
      texts.push(await sttPart(base, key, s, prompt, parts[i]));
    }
    progress(100, 'Selesai.');
    return cleanRepeats(texts.join('\n\n').trim());
  } finally { busy = false; curCtl = null; }
}

// ---------- notulen (LLM)
async function chat(provider, model, key, prompt) {
  const ctl = new AbortController(), to = setTimeout(() => ctl.abort(), 600000);
  try {
    let r, v;
    if (provider === 'gemini') {
      r = await fetch(`${GEMINI}/models/${encodeURIComponent(model.replace(/^models\//, ''))}:generateContent`, {
        method: 'POST', signal: ctl.signal, headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key },
        body: JSON.stringify({ contents: [{ role: 'user', parts: [{ text: prompt }] }], generationConfig: { temperature: 0.2 } }),
      });
      v = await r.json().catch(() => ({}));
      if (!r.ok) throw `API menolak (${r.status}): ${(v.error && v.error.message) || 'kesalahan tidak diketahui'}`;
      const t = ((v.candidates || [])[0] || {}).content;
      const txt = t && t.parts ? t.parts.map(p => p.text || '').join('') : '';
      if (!txt) throw 'Respons AI kosong.';
      return txt;
    }
    r = await fetch(`${PROVIDER_BASE[provider] || PROVIDER_BASE.groq}/chat/completions`, {
      method: 'POST', signal: ctl.signal, headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + key },
      body: JSON.stringify({ model, temperature: 0.2, messages: [{ role: 'user', content: prompt }] }),
    });
    v = await r.json().catch(() => ({}));
    if (!r.ok) throw `API menolak (${r.status}): ${(v.error && v.error.message) || 'kesalahan tidak diketahui'}`;
    const c = v.choices && v.choices[0] && v.choices[0].message && v.choices[0].message.content;
    if (!c) throw 'Respons AI kosong.';
    return c;
  } catch (e) {
    if (typeof e === 'string') throw e;
    throw `Gagal terhubung: ${(e && e.message) || e} (periksa koneksi internet)`;
  } finally { clearTimeout(to); }
}

// ---------- riwayat
const meetings = () => { const a = J('nsp_meetings', []); return Array.isArray(a) ? a : []; };

// ---------- daftar perintah (sama persis dengan perintah Tauri di main.rs)
const CMD = {
  get_settings: async () => getSettings(),
  save_settings: async ({ settings }) => { ls.set('nsp_settings', JSON.stringify(settings)); },
  set_api_key: async ({ provider, key }) => { if (!key.trim()) ls.del('nsp_key_' + provider); else ls.set('nsp_key_' + provider, key.trim()); },
  has_api_key: async ({ provider }) => !!getKey(provider),
  license_status: async () => licStatus(),
  activate_license: async ({ key }) => { const l = licLoad(); await verifyKey(key, l.machine); l.key = key.trim(); ls.set('nsp_lic', JSON.stringify(l)); return licStatus(); },
  list_templates: async () => TEMPLATES.map(t => ({ id: t.id, nama: t.nama })),
  get_template: async ({ id }) => getTemplate(id),
  start_recording: async (a) => startRecording(a && a.system, a && a.live !== false),
  set_live_transcribe: async (a) => { setLiveStreamer(a && a.enabled); },
  pause_recording: async () => pauseRecording(),
  resume_recording: async () => resumeRecording(),
  stop_recording: async () => stopRecording(),
  download_audio: async ({ path }) => downloadAudio(path),
  transcribe: async ({ path }) => transcribe(path),
  cancel_job: async () => { cancelFlag = true; try { if (curCtl) curCtl.abort(); } catch { /* abaikan */ } },
  build_prompt: async ({ meta, transcript }) => { const s = await getSettings(); return buildPrompt(s, meta, transcript, (await getTemplate('umum')).prompt); },
  generate_notes: async ({ meta, transcript }) => {
    await ensureLic();
    if (!transcript.trim()) throw 'Transkrip masih kosong.';
    const s = await getSettings(), key = getKey(s.llm_provider);
    if (!key) throw `API key ${s.llm_provider} belum diisi (Pengaturan).`;
    return chat(s.llm_provider, s.llm_model, key, buildPrompt(s, meta, transcript, (await getTemplate('umum')).prompt));
  },
  export_docx: async ({ path, markdown }) => download(path, markdownToDocx(markdown), 'application/vnd.openxmlformats-officedocument.wordprocessingml.document'),
  export_pdf: async ({ path, markdown }) => download(path, markdownToPdf(markdown), 'application/pdf'),
  save_text: async ({ path, text }) => download(path, text, 'text/plain;charset=utf-8'),
  save_meeting: async ({ meeting }) => {
    const m = Object.assign({}, meeting); if (!m.id) m.id = String(Date.now()); if (!m.created) m.created = nowS();
    m.id = String(m.id).replace(/\D/g, '');
    const a = meetings(), i = a.findIndex(x => x.id === m.id); if (i >= 0) a[i] = m; else a.push(m);
    ls.set('nsp_meetings', JSON.stringify(a)); return m.id;
  },
  list_meetings: async () => meetings().map(m => ({ id: m.id, title: m.title, created: m.created })).sort((a, b) => b.created - a.created),
  load_meeting: async ({ id }) => { const m = meetings().find(x => x.id === String(id).replace(/\D/g, '')); if (!m) throw 'Rapat tidak ditemukan.'; return m; },
  delete_meeting: async ({ id }) => { ls.set('nsp_meetings', JSON.stringify(meetings().filter(x => x.id !== String(id).replace(/\D/g, '')))); },
  list_models: async () => [],
  download_model: async () => { throw 'Mesin lokal tidak tersedia di versi web.'; },
};

window.__WEB__ = true;
window.__TAURI__ = {
  core: { invoke: (c, a) => (CMD[c] ? CMD[c](a || {}) : Promise.reject('Perintah tidak dikenal: ' + c)) },
  dialog: { open: () => pickFile(), save: async o => (o && o.defaultPath) || 'berkas' },
  webview: {
    getCurrentWebview: () => ({
      onDragDropEvent: cb => window.addEventListener('drop', e => {
        e.preventDefault();
        const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
        if (f) cb({ payload: { type: 'drop', paths: [regFile(f)] } });
      }),
    }),
  },
  event: { listen: (n, cb) => { (L[n] = L[n] || []).push(cb); return Promise.resolve(() => { }); } },
};

if ('serviceWorker' in navigator) window.addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => { }));
})();
