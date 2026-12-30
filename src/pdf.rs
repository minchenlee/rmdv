//! PDF → markdown via liteparse (PDFium-backed, local-only). Feature-gated
//! behind `pdf`. PDFium is loaded at runtime by dlopen; the dylib must sit
//! next to the executable (in the .app: `Contents/MacOS/libpdfium.dylib`; on
//! Windows: `pdfium.dll`, which the installer puts beside `rmdv.exe`).
//!
//! OCR (Tesseract) is intentionally disabled — `liteparse` is pulled with
//! `default-features = false`, so scanned/image-only PDFs yield no text. The
//! common case (PDFs with a native text layer) works without it.

use liteparse::config::ImageMode;
use liteparse::extract::extract_pages_from_input;
use liteparse::types::PdfInput;
use liteparse::{LiteParse, LiteParseConfig, OutputFormat};

/// Extract a PDF file's text as markdown. Blocking: PDFium is synchronous and
/// holds a process-global lock, so callers should run this on a blocking thread.
pub fn pdf_to_markdown(path: &std::path::Path) -> Result<String, String> {
    #[cfg(windows)]
    keep_working_folder_out_of_dll_search();
    let input = PdfInput::Path(path.to_string_lossy().into_owned());

    let pages = extract_pages_from_input(&input, None, usize::MAX, None)
        .map_err(|e| explain(&e.to_string()))?;

    let config = LiteParseConfig {
        output_format: OutputFormat::Markdown,
        ocr_enabled: false,
        // Strip raster image refs: we have no bytes to back them (no Embed),
        // and dangling `![](image_pN_K.png)` links would render broken.
        image_mode: ImageMode::Off,
        extract_links: true,
        ..LiteParseConfig::default()
    };

    let result = LiteParse::new(config).parse_from_pages(pages, Vec::new());
    Ok(result.text)
}

/// What to tell the reader about an error of the extraction.
fn explain(error: &str) -> String {
    if !error.contains("could not find pdfium") {
        return format!("pdf parse failed: {error}");
    }
    if cfg!(windows) {
        // The release also has a bare rmdv.exe.
        "rmdv needs pdfium.dll beside rmdv.exe to open PDFs. The rmdv installer puts it there."
            .into()
    } else {
        format!("rmdv cannot find its PDFium library, which it needs to open PDFs: {error}")
    }
}

/// PDFium's loader ends with a search by name, and Windows looks in the
/// working folder then. That can be a folder of notes from anywhere, so a
/// `pdfium.dll` in it must not be run.
#[cfg(windows)]
fn keep_working_folder_out_of_dll_search() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }
    // SAFETY: the argument is an empty NUL-terminated string, which removes
    // the working folder from the search.
    unsafe { SetDllDirectoryW([0u16].as_ptr()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_explained() {
        let missing = explain("could not find pdfium shared library. Last error: x");
        assert!(missing.starts_with("rmdv "), "{missing}");
        assert_eq!(explain("bad file"), "pdf parse failed: bad file");
    }
}
