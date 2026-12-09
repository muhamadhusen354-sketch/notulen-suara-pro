//! Penulis .pdf minimal tanpa dependensi eksternal (paralel dengan docx.rs untuk .docx).
//! Mendukung Markdown: judul (#), subjudul (##), butir (- / *), paragraf, dan tabel pipa.
//! Font: Helvetica / Helvetica-Bold bawaan PDF (encoding WinAnsi / Latin-1).

const PW: f32 = 595.28; // lebar A4 dalam poin (210 mm)
const PH: f32 = 841.89; // tinggi A4 dalam poin (297 mm)
const MG: f32 = 56.7;   // margin 20 mm

/// Satu baris logis hasil parsing Markdown (sebelum dibungkus ke lebar halaman).
struct Line { size: f32, bold: bool, indent: f32, text: String }

/// Tulis teks sebagai string PDF: escape `( ) \` dan petakan karakter tak didukung ke Latin-1.
fn push_text(out: &mut Vec<u8>, s: &str) {
    for ch in s.chars() {
        let cp = ch as u32;
        let mapped: u8 = match cp {
            0x2018 | 0x2019 | 0x02BC => 0x27, // tanda kutip tunggal
            0x201C | 0x201D => 0x22,          // tanda kutip ganda
            0x2013 | 0x2014 => 0x2D,          // tanda pisah
            0x2022 => 0x2D,                   // bullet
            0x2026 => 0x2E,                   // elipsis
            0x2265 => 0x3E,                   // >=
            0x2264 => 0x3C,                   // <=
            0xA0 => 0x20,                     // spasi tak terputus
            _ if cp < 0x80 => cp as u8,       // ASCII
            0xA1..=0xFF => cp as u8,          // Latin-1
            _ => 0x3F,                        // lainnya -> ?
        };
        if mapped == b'(' || mapped == b')' || mapped == b'\\' { out.push(b'\\'); }
        out.push(mapped);
    }
}

/// Bungkus satu baris logis menjadi beberapa baris fisik sesuai lebar yang tersedia.
fn wrap(text: &str, size: f32, avail_pt: f32, bold: bool) -> Vec<String> {
    let factor = if bold { 0.55 } else { 0.5 };
    let maxc = ((avail_pt / (size * factor)).floor() as usize).max(8);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let wl = word.chars().count();
        if cur.is_empty() {
            if wl > maxc {
                let mut chars: Vec<char> = word.chars().collect();
                while chars.len() > maxc { out.push(chars.drain(0..maxc).collect()); }
                cur = chars.into_iter().collect();
            } else { cur.push_str(word); }
        } else if cur.chars().count() + 1 + wl <= maxc {
            cur.push(' '); cur.push_str(word);
        } else {
            out.push(std::mem::take(&mut cur));
            if wl > maxc {
                let mut chars: Vec<char> = word.chars().collect();
                while chars.len() > maxc { out.push(chars.drain(0..maxc).collect()); }
                cur = chars.into_iter().collect();
            } else { cur.push_str(word); }
        }
    }
    if !cur.is_empty() || out.is_empty() { out.push(cur); }
    out
}

/// Parse Markdown menjadi daftar baris logis.
fn layout(md: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut tbl: Vec<Vec<String>> = Vec::new();
    fn flush(tbl: &mut Vec<Vec<String>>, out: &mut Vec<Line>) {
        if tbl.is_empty() { return; }
        for (i, r) in tbl.iter().enumerate() {
            out.push(Line { size: 9.0, bold: i == 0, indent: 8.0, text: r.join("  |  ") });
        }
        out.push(Line { size: 6.0, bold: false, indent: 0.0, text: String::new() });
        tbl.clear();
    }
    for raw in md.lines() {
        let s = raw.trim();
        if s.starts_with('|') {
            let cells: Vec<String> = s.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            if cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')) { continue; }
            tbl.push(cells);
            continue;
        }
        flush(&mut tbl, &mut out);
        if s.is_empty() { out.push(Line { size: 6.0, bold: false, indent: 0.0, text: String::new() }); continue; }
        if let Some(t) = s.strip_prefix("# ") {
            out.push(Line { size: 17.0, bold: true, indent: 0.0, text: t.to_string() });
        } else if let Some(t) = s.strip_prefix("## ") {
            out.push(Line { size: 12.5, bold: true, indent: 0.0, text: t.to_string() });
        } else if let Some(t) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
            out.push(Line { size: 10.0, bold: false, indent: 14.0, text: format!("- {t}") });
        } else {
            out.push(Line { size: 10.0, bold: false, indent: 0.0, text: s.to_string() });
        }
    }
    flush(&mut tbl, &mut out);
    out
}

/// Susun baris logis menjadi halaman-halaman berisi content stream PDF.
fn paginate(lines: &[Line]) -> Vec<Vec<u8>> {
    let avail = PW - 2.0 * MG;
    let mut pages: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut y = PH - MG;
    for ln in lines {
        let lh = ln.size * 1.4;
        for w in wrap(&ln.text, ln.size, avail - ln.indent, ln.bold) {
            if y - lh < MG { pages.push(std::mem::take(&mut cur)); y = PH - MG; }
            y -= lh;
            let font = if ln.bold { "F2" } else { "F1" };
            cur.extend_from_slice(format!("BT /{font} {:.1} Tf 1 0 0 1 {:.2} {:.2} Tm (", ln.size, MG + ln.indent, y).as_bytes());
            push_text(&mut cur, &w);
            cur.extend_from_slice(b") Tj ET\n");
        }
    }
    if !cur.is_empty() || pages.is_empty() { pages.push(cur); }
    pages
}

pub fn markdown_to_pdf(md: &str) -> Result<Vec<u8>, String> {
    let pages = paginate(&layout(md));
    let n = pages.len();

    // Nomor objek: 1 katalog, 2 pages, 3 font biasa, 4 font tebal.
    // Untuk halaman ke-p (mulai 0): objek halaman = 5+2p, content = 6+2p.
    let mut objects: Vec<Vec<u8>> = Vec::with_capacity(4 + 2 * n);
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..n).map(|p| format!("{} 0 R", 5 + 2 * p)).collect();
    objects.push(format!("<< /Type /Pages /Kids [ {} ] /Count {n} >>", kids.join(" ")).into_bytes());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
    for (p, stream) in pages.iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PW:.2} {PH:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", 6 + 2 * p).into_bytes());
        let mut c = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        c.extend_from_slice(stream);
        c.extend_from_slice(b"\nendstream");
        objects.push(c);
    }

    let mut pdf: Vec<u8> = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize; objects.len() + 1];
    for (i, o) in objects.iter().enumerate() {
        let num = i + 1;
        offsets[num] = pdf.len();
        pdf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(o);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for i in 1..=objects.len() {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offsets[i]).as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF", objects.len() + 1, xref).as_bytes());
    Ok(pdf)
}
