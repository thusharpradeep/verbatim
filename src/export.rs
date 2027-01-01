use crate::assign::join;
use crate::store::Doc;
use crate::style::{pieces, House};
use std::io::Write;
use std::path::Path;

pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn esc(s: &str) -> String {
    s.chars().filter(|c| *c >= ' ' || *c == '\t').collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn who(d: &Doc, i: i32) -> &str {
    d.speakers.get(i.max(0) as usize).map_or("Unknown", |s| s.name.as_str())
}
fn caution(d: &Doc) -> Option<String> {
    match d.to_review() {
        0 => None,
        1 => Some("1 place is still marked for review.".into()),
        n => Some(format!("{n} places are still marked for review.")),
    }
}

pub fn write(d: &Doc, path: &Path, times: bool, h: &House) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let r = match ext.as_str() {
        "docx" => docx(d, path, times, h),
        "srt" => std::fs::write(path, srt(d, h)).map_err(|e| e.to_string()),
        "txt" => std::fs::write(path, txt(d, times, h)).map_err(|e| e.to_string()),
        _ => Err("Choose a name ending in .docx, .txt or .srt".into()),
    };
    r.map_err(|e| format!("The file could not be saved. If it is open in another program, close it and try again.\n{e}"))
}

pub fn txt(d: &Doc, times: bool, h: &House) -> String {
    let mut s = format!("{}\r\nLength {}\r\n", d.name, clock(d.ms));
    if let Some(c) = caution(d) {
        s += &format!("{c}\r\n")
    }
    s += "\r\n";
    for p in pieces(d, h) {
        if times {
            s += &format!("[{}] ", clock(p.s))
        }
        if p.first {
            s += &format!("{}: ", who(d, p.spk))
        }
        s += &format!("{}\r\n\r\n", p.text);
    }
    s
}

pub fn srt(d: &Doc, h: &House) -> String {
    let t = |ms: i64| format!("{},{:03}", clock(ms), ms.max(0) % 1000);
    let mut s = String::new();
    let mut n = 0;
    let mut last = -1;
    for r in d.rows.iter().filter(|r| r.counts()) {
        let mut put = |a: i64, b: i64, x: &str| {
            n += 1;
            let name = if r.spk != last { format!("{}: ", who(d, r.spk)) } else { String::new() };
            last = r.spk;
            s += &format!("{n}\r\n{} --> {}\r\n{name}{}\r\n\r\n", t(a), t(b.max(a + 300)), h.show(x));
        };
        if r.words.is_empty() {
            put(r.s, r.e, &r.text);
            continue;
        }
        let mut lo = 0;
        let mut chars = 0;
        for j in 0..r.words.len() {
            chars += r.words[j].t.chars().count() + 1;
            if j + 1 == r.words.len() || chars > 72 || r.words[j].e - r.words[lo].s > 5500 {
                put(r.words[lo].s, r.words[j].e, &join(&r.words[lo..=j]));
                lo = j + 1;
                chars = 0;
            }
        }
    }
    s
}

fn docx(d: &Doc, path: &Path, times: bool, h: &House) -> Result<(), String> {
    let run = |t: &str, pr: &str| format!("<w:r><w:rPr>{pr}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(t));
    let mut b = format!("<w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr>{}</w:p>", run(&d.name, ""));
    b += &format!("<w:p><w:pPr><w:pStyle w:val=\"Subtitle\"/></w:pPr>{}</w:p>", run(&format!("Length {}. {}Machine-made transcript. Check it against the recording before relying on it.", clock(d.ms), caution(d).map(|c| c + " ").unwrap_or_default()), ""));
    for r in pieces(d, h) {
        let mut p = String::new();
        if times {
            p += &run(&clock(r.s), "<w:color w:val=\"6B7280\"/><w:sz w:val=\"18\"/>");
            p += "<w:r><w:tab/></w:r>";
        }
        if r.first {
            p += &run(&format!("{}: ", who(d, r.spk)), "<w:b/>");
        }
        // The letters of 13th are raised.
        let mut at = 0;
        for (x, y) in crate::style::raised(&r.text) {
            p += &run(&r.text[at..x], "");
            p += &run(&r.text[x..y], "<w:vertAlign w:val=\"superscript\"/>");
            at = y;
        }
        p += &run(&r.text[at..], "");
        let gap = if r.first { 160 } else { 60 };
        let ind = if times { "<w:tabs><w:tab w:val=\"left\" w:pos=\"1100\"/></w:tabs>" } else { "" };
        let ind2 = if times { "<w:ind w:left=\"1100\" w:hanging=\"1100\"/>" } else { "" };
        b += &format!("<w:p><w:pPr>{ind}<w:spacing w:before=\"{gap}\" w:after=\"0\" w:line=\"276\" w:lineRule=\"auto\"/>{ind2}</w:pPr>{p}</w:p>");
    }
    const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let files = [
        ("[Content_Types].xml", format!("{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/></Types>")),
        ("_rels/.rels", format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/></Relationships>")),
        ("word/styles.xml", format!("{head}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"60\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"Subtitle\"><w:name w:val=\"Subtitle\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"240\"/></w:pPr><w:rPr><w:color w:val=\"6B7280\"/><w:sz w:val=\"20\"/></w:rPr></w:style></w:styles>")),
        ("word/footer1.xml", format!("{head}<w:ftr {NS}><w:p><w:pPr><w:jc w:val=\"right\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Page </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>")),
        ("word/document.xml", format!("{head}<w:document {NS}><w:body>{b}<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rId2\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1300\" w:right=\"1300\" w:bottom=\"1200\" w:left=\"1300\" w:header=\"700\" w:footer=\"600\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
    ];
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    for (n, x) in files {
        z.start_file(n, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        z.write_all(x.as_bytes()).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}
