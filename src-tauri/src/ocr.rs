//! Optional OCR for scanned documents.
//!
//! NovaMind does not bundle an OCR engine. If Tesseract (and Poppler's
//! `pdftoppm` for PDFs) is installed and OCR is enabled in Settings, scanned
//! PDFs and images can be read. The binaries are invoked directly — never
//! through a shell — with fixed arguments, a page cap and a timeout, and the
//! work is recorded in the audit log by the knowledge importer.

use crate::error::{AppError, AppResult};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_PAGES: usize = 80;
const PAGE_TIMEOUT: Duration = Duration::from_secs(120);
const PDF_TIMEOUT: Duration = Duration::from_secs(180);

pub fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn tesseract() -> Option<PathBuf> {
    find_on_path(&["tesseract.exe", "tesseract"])
}

fn pdftoppm() -> Option<PathBuf> {
    find_on_path(&["pdftoppm.exe", "pdftoppm"])
}

/// (tesseract, pdftoppm) availability, for the settings screen.
pub fn availability() -> (bool, bool) {
    (tesseract().is_some(), pdftoppm().is_some())
}

fn valid_languages(languages: &str) -> String {
    let joined: Vec<&str> = languages
        .split(['+', ',', ' '])
        .map(|part| part.trim())
        .filter(|part| {
            !part.is_empty() && part.len() <= 8 && part.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .collect();
    if joined.is_empty() {
        "eng".into()
    } else {
        joined.join("+")
    }
}

async fn run(
    mut command: tokio::process::Command,
    timeout: Duration,
    what: &str,
) -> AppResult<Vec<u8>> {
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    let child = command
        .spawn()
        .map_err(|e| AppError::io(format!("Could not start {what}: {e}")))?;
    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(AppError::io(format!("{what} failed: {e}"))),
        Err(_) => {
            return Err(AppError::validation(format!(
                "{what} timed out and was stopped."
            )))
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail: String = stderr.chars().take(300).collect();
        return Err(AppError::provider(format!(
            "{what} exited with {}. {}",
            output.status.code().unwrap_or(-1),
            detail.trim()
        )));
    }
    Ok(output.stdout)
}

/// OCR a single image (PNG/JPEG/TIFF/BMP/WebP) with Tesseract.
pub async fn ocr_image(path: &Path, languages: &str) -> AppResult<String> {
    let Some(binary) = tesseract() else {
        return Err(AppError::validation(
            "Tesseract is not installed. Install it and make sure `tesseract` is on PATH.",
        ));
    };
    if !path.is_file() {
        return Err(AppError::not_found("The image to OCR does not exist."));
    }
    let mut command = tokio::process::Command::new(binary);
    command
        .arg(path)
        .arg("stdout")
        .arg("-l")
        .arg(valid_languages(languages));
    let stdout = run(command, PAGE_TIMEOUT, "Tesseract").await?;
    let text = String::from_utf8_lossy(&stdout).to_string();
    let cleaned = crate::security::tidy_text(&text);
    if cleaned.trim().is_empty() {
        return Err(AppError::validation("OCR found no text in that image."));
    }
    Ok(cleaned)
}

/// OCR every page of a PDF. Pages are rasterised with `pdftoppm` at 200 dpi and
/// joined with form feeds so page numbers survive into citations.
pub async fn ocr_pdf(path: &Path, languages: &str) -> AppResult<(String, i64)> {
    let Some(tesseract_bin) = tesseract() else {
        return Err(AppError::validation(
            "Tesseract is not installed. Install it and make sure `tesseract` is on PATH.",
        ));
    };
    let Some(poppler_bin) = pdftoppm() else {
        return Err(AppError::validation(
            "Poppler's `pdftoppm` is required to OCR PDFs. Install Poppler and put it on PATH.",
        ));
    };
    if !path.is_file() {
        return Err(AppError::not_found("The PDF to OCR does not exist."));
    }

    let stamp = crate::db::new_id("ocr");
    let dir = std::env::temp_dir().join(stamp);
    std::fs::create_dir_all(&dir)?;

    let result = ocr_pdf_inner(path, languages, tesseract_bin, poppler_bin, &dir).await;
    let _ = std::fs::remove_dir_all(&dir);
    result
}

async fn ocr_pdf_inner(
    path: &Path,
    languages: &str,
    tesseract_bin: PathBuf,
    poppler_bin: PathBuf,
    dir: &Path,
) -> AppResult<(String, i64)> {
    let prefix = dir.join("page");
    let mut command = tokio::process::Command::new(poppler_bin);
    command
        .arg("-r")
        .arg("200")
        .arg("-png")
        .arg("-l")
        .arg(MAX_PAGES.to_string())
        .arg(path)
        .arg(&prefix);
    run(command, PDF_TIMEOUT, "pdftoppm").await?;

    let mut pages: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    pages.sort();
    if pages.is_empty() {
        return Err(AppError::validation("Poppler produced no page images."));
    }

    let mut text = String::new();
    for (index, page) in pages.iter().enumerate() {
        let mut command = tokio::process::Command::new(&tesseract_bin);
        command
            .arg(page)
            .arg("stdout")
            .arg("-l")
            .arg(valid_languages(languages));
        let stdout = run(command, PAGE_TIMEOUT, "Tesseract").await?;
        let page_text = crate::security::tidy_text(&String::from_utf8_lossy(&stdout));
        if index > 0 {
            text.push('\u{0c}');
        }
        text.push_str(&page_text);
    }
    let pages = pages.len() as i64;
    if text.trim().is_empty() {
        return Err(AppError::validation("OCR read no text from that PDF."));
    }
    Ok((text, pages))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_list_is_sanitised() {
        assert_eq!(valid_languages("eng+deu"), "eng+deu");
        assert_eq!(valid_languages(" eng , deu "), "eng+deu");
        assert_eq!(valid_languages("../etc/passwd"), "eng");
        assert_eq!(valid_languages("   "), "eng");
    }

    #[test]
    fn availability_does_not_panic() {
        let _ = availability();
    }
}
