//! Document text extraction. Everything happens locally; nothing is uploaded.
//!
//! Supported: plain text formats, Markdown, CSV/TSV, JSON, HTML, PDF and DOCX.
//! PDF and DOCX parsing are best-effort: they return the text a reader would see,
//! not layout. Scanned PDFs without a text layer cannot be read (no OCR bundled).

use crate::error::{AppError, AppResult};
use crate::security;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Extracted {
    pub title: String,
    pub text: String,
    pub pages: i64,
    pub kind: String,
}

const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub fn kind_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "txt".to_string())
}

pub fn title_of(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string()
}

pub fn is_supported(path: &Path) -> bool {
    matches!(
        kind_of(path).as_str(),
        "txt"
            | "md"
            | "markdown"
            | "csv"
            | "tsv"
            | "json"
            | "log"
            | "yaml"
            | "yml"
            | "xml"
            | "html"
            | "htm"
            | "pdf"
            | "docx"
            | "rtf"
    )
}

pub fn extract_file(path: &Path) -> AppResult<Extracted> {
    let meta = std::fs::metadata(path)
        .map_err(|e| AppError::io(format!("Could not read {}: {e}", path.display())))?;
    if meta.len() > MAX_BYTES {
        return Err(AppError::validation(format!(
            "{} is {:.1} MB. Files larger than {} MB are not imported.",
            path.display(),
            meta.len() as f64 / 1_048_576.0,
            MAX_BYTES / 1_048_576
        )));
    }
    let kind = kind_of(path);
    let title = title_of(path);
    let (text, pages) = match kind.as_str() {
        "pdf" => extract_pdf(path)?,
        "docx" => (extract_docx(path)?, 1),
        "html" | "htm" => {
            let raw = std::fs::read_to_string(path).unwrap_or_default();
            let (title_tag, _desc, _date, text) = security::html_to_text(&raw);
            let _ = title_tag;
            (text, 1)
        }
        "rtf" => (extract_rtf(path)?, 1),
        _ => {
            let bytes = std::fs::read(path)?;
            if security::looks_binary(&bytes) {
                return Err(AppError::validation(format!(
                    "{} looks like a binary file. Supported formats: text, Markdown, CSV, JSON, HTML, PDF and DOCX.",
                    path.display()
                )));
            }
            (String::from_utf8_lossy(&bytes).to_string(), 1)
        }
    };
    let text = security::tidy_text(&text);
    if text.trim().is_empty() {
        return Err(AppError::validation(format!(
            "No readable text was found in {}. If it is a scanned PDF, it has no text layer and needs OCR outside NovaMind.",
            path.display()
        )));
    }
    Ok(Extracted {
        title,
        text,
        pages,
        kind,
    })
}

/// pdf-extract inserts a form feed between pages, which NovaMind keeps as the
/// page separator used for citations.
fn extract_pdf(path: &Path) -> AppResult<(String, i64)> {
    let text = pdf_extract::extract_text(path).map_err(|e| {
        AppError::validation(format!(
            "Could not extract text from {} ({e}). Encrypted or image-only PDFs are not supported.",
            path.display()
        ))
    })?;
    let pages = if text.contains('\u{0c}') {
        text.split('\u{0c}')
            .filter(|p| !p.trim().is_empty())
            .count()
            .max(1) as i64
    } else {
        1
    };
    Ok((text, pages))
}

fn extract_docx(path: &Path) -> AppResult<String> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AppError::validation(format!("Not a valid DOCX file: {e}")))?;
    let mut xml = String::new();
    {
        let mut doc = archive
            .by_name("word/document.xml")
            .map_err(|_| AppError::validation("The DOCX file has no document body."))?;
        doc.read_to_string(&mut xml)?;
    }

    let mut text = String::new();
    let mut in_text = false;
    let mut reader = Reader::from_str(&xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let local = name.local_name();
                match local.into_inner() {
                    "t" => in_text = true,
                    "tab" => text.push('\t'),
                    "br" => text.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let local = name.local_name();
                match local.into_inner() {
                    "t" => in_text = false,
                    "p" => text.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                if name.local_name().into_inner() == "tab" {
                    text.push('\t');
                }
            }
            Ok(Event::Text(t)) => {
                if in_text {
                    let raw = t.as_ref();
                    text.push_str(&security::decode_entities(raw));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AppError::validation(format!(
                    "Could not read the DOCX body: {e}"
                )))
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(text)
}

/// Minimal RTF reader: drops control words and groups, keeps visible text.
fn extract_rtf(path: &Path) -> AppResult<String> {
    let raw = std::fs::read_to_string(path)?;
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    let mut skip_group_depth = 0usize;
    let mut depth = 0usize;
    while let Some(ch) = chars.next() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if skip_group_depth > 0 && depth < skip_group_depth {
                    skip_group_depth = 0;
                }
            }
            '\\' => {
                let mut word = String::new();
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_alphabetic() {
                        word.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if matches!(
                    word.as_str(),
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header" | "footer"
                ) {
                    skip_group_depth = if depth > 0 { depth } else { 0 };
                }
                if word == "par" || word == "line" {
                    out.push('\n');
                } else if word == "tab" {
                    out.push('\t');
                }
                if let Some(&next) = chars.peek() {
                    if next == ' ' {
                        chars.next();
                    }
                }
            }
            '\r' | '\n' => {}
            _ => {
                if skip_group_depth == 0 {
                    out.push(ch);
                }
            }
        }
    }
    Ok(out)
}

/// Read a text preview for chat attachments without importing the file.
pub fn preview_for_chat(path: &Path, max_chars: usize) -> AppResult<String> {
    let extracted = extract_file(path)?;
    let mut text = extracted.text;
    if text.chars().count() > max_chars {
        text = text.chars().take(max_chars).collect::<String>();
        text.push_str("\n… (truncated)");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("novamind-extract-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let mut f = File::create(&path).unwrap();
        f.write_all(bytes).unwrap();
        path
    }

    #[test]
    fn reads_plain_text() {
        let p = temp_file("note.txt", b"Hello\n\nWorld");
        let out = extract_file(&p).unwrap();
        // tidy_text collapses runs of blank lines.
        assert_eq!(out.text, "Hello\nWorld");
        assert_eq!(out.title, "note");
        assert_eq!(out.kind, "txt");
    }

    #[test]
    fn reads_html_as_text() {
        let p = temp_file("page.html", b"<html><head><title>T</title><style>x{}</style></head><body><p>Visible text</p><script>bad()</script></body></html>");
        let out = extract_file(&p).unwrap();
        assert!(out.text.contains("Visible text"));
        assert!(!out.text.contains("bad()"));
    }

    #[test]
    fn rejects_binary() {
        let p = temp_file("blob.bin", &[0u8, 1, 2, 3, 0, 255]);
        // .bin is treated as text, so it must be rejected by the binary sniff.
        assert!(extract_file(&p).is_err());
    }

    #[test]
    fn reports_supported_formats() {
        assert!(is_supported(Path::new("a.pdf")));
        assert!(is_supported(Path::new("a.DOCX")));
        assert!(!is_supported(Path::new("a.exe")));
    }
}
