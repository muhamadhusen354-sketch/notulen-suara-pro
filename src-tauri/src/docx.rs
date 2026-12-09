//! Penulis .docx asli (bukan HTML bertitel .doc). Mendukung judul, tebal, butir, dan tabel Markdown.
use std::io::{Cursor, Write};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn runs(text: &str, bold_all: bool, size: Option<u32>) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        if part.is_empty() { continue; }
        let b = if bold_all || i % 2 == 1 { "<w:b/>" } else { "" };
        let sz = size.map(|s| format!("<w:sz w:val=\"{s}\"/>")).unwrap_or_default();
        out.push_str(&format!("<w:r><w:rPr>{b}{sz}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(part)));
    }
    out
}

fn para(inner: &str, ppr: &str) -> String { format!("<w:p><w:pPr>{ppr}</w:pPr>{inner}</w:p>") }

fn table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let w = 9638 / cols;
    let b = |n: &str| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>");
    let mut x = format!("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{}{}{}{}{}{}</w:tblBorders></w:tblPr><w:tblGrid>",
        b("top"), b("left"), b("bottom"), b("right"), b("insideH"), b("insideV"));
    x.push_str(&format!("<w:gridCol w:w=\"{w}\"/>").repeat(cols));
    x.push_str("</w:tblGrid>");
    for (i, r) in rows.iter().enumerate() {
        x.push_str("<w:tr>");
        for c in 0..cols {
            let txt = r.get(c).map(String::as_str).unwrap_or("");
            let shade = if i == 0 { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"D9E2F3\"/>" } else { "" };
            x.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{shade}</w:tcPr>{}</w:tc>",
                para(&runs(txt, i == 0, Some(20)), "")));
        }
        x.push_str("</w:tr>");
    }
    x.push_str("</w:tbl>");
    x + "<w:p/>"
}

pub fn markdown_to_docx(md: &str) -> Result<Vec<u8>, String> {
    let (mut body, mut tbl): (String, Vec<Vec<String>>) = (String::new(), Vec::new());
    for line in md.lines() {
        let s = line.trim();
        if s.starts_with('|') {
            let cells: Vec<String> = s.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            if cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')) { continue; }
            tbl.push(cells);
            continue;
        }
        if !tbl.is_empty() { body.push_str(&table(&tbl)); tbl.clear(); }
        if s.is_empty() { continue; }
        if let Some(t) = s.strip_prefix("# ") {
            body.push_str(&para(&runs(t, true, Some(32)), "<w:spacing w:after=\"200\"/><w:jc w:val=\"center\"/>"));
        } else if let Some(t) = s.strip_prefix("## ") {
            body.push_str(&para(&runs(t, true, Some(26)), "<w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/>"));
        } else if let Some(t) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
            body.push_str(&para(&runs(&format!("• {t}"), false, None), "<w:ind w:left=\"360\" w:hanging=\"240\"/>"));
        } else {
            body.push_str(&para(&runs(s, false, None), "<w:spacing w:after=\"80\"/>"));
        }
    }
    if !tbl.is_empty() { body.push_str(&table(&tbl)); }

    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let doc = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document {ns}><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    let styles = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:styles {ns}><w:docDefaults><w:rPrDefault><w:rPr>\
<w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:lang w:val=\"id-ID\"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>");
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let drels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";

    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [("[Content_Types].xml", ct), ("_rels/.rels", rels), ("word/document.xml", doc.as_str()),
                         ("word/_rels/document.xml.rels", drels), ("word/styles.xml", styles.as_str())] {
        zw.start_file(name, o.clone()).map_err(|e| e.to_string())?;
        zw.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zw.finish().map_err(|e| e.to_string())?.into_inner())
}
