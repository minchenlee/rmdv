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

/// Extract a PDF file's text as markdown, empty when no page holds any text
/// (scans, pictures, blank pages). Blocking: PDFium is synchronous and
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
    // A page without text comes out as an empty code block, so the markdown
    // itself does not tell that there was nothing to extract.
    if result.pages.iter().all(|page| page.text.trim().is_empty()) {
        return Ok(String::new());
    }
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

    /// A page that shows `line`.
    fn text_page(line: &str) -> String {
        format!("BT /F1 18 Tf 72 700 Td ({line}) Tj ET")
    }

    /// A page filled by a picture, as a scanner writes it.
    const PICTURE_PAGE: &str = "q 595 0 0 842 0 0 cm \
        BI /W 2 /H 2 /CS /G /BPC 8 /F /AHx ID 00FF FF00> EI Q";

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rmdv-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// Writes a PDF whose pages have these content streams.
    fn pdf(name: &str, pages: &[String]) -> std::path::PathBuf {
        let kids: Vec<String> = (0..pages.len())
            .map(|i| format!("{} 0 R", 4 + 2 * i))
            .collect();
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            format!(
                "<</Type/Pages/Count {}/Kids[{}]>>",
                pages.len(),
                kids.join(" ")
            ),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_string(),
        ];
        for (i, content) in pages.iter().enumerate() {
            objects.push(format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]\
                 /Resources<</Font<</F1 3 0 R>>>>/Contents {} 0 R>>",
                5 + 2 * i
            ));
            objects.push(format!(
                "<</Length {}>>stream\n{content}\nendstream",
                content.len()
            ));
        }
        let mut out = "%PDF-1.7\n".to_string();
        let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for (i, object) in objects.iter().enumerate() {
            xref += &format!("{:010} 00000 n \n", out.len());
            out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
        }
        let start = out.len();
        out += &format!(
            "{xref}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
            objects.len() + 1
        );
        let path = temp_file(name);
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn pages_without_text_give_an_empty_document() {
        let scans = vec![PICTURE_PAGE.to_string(); 3];
        assert_eq!(
            pdf_to_markdown(&pdf("scans.pdf", &scans)),
            Ok(String::new())
        );
        let blank = [String::new()];
        assert_eq!(
            pdf_to_markdown(&pdf("blank.pdf", &blank)),
            Ok(String::new())
        );
    }

    #[test]
    fn one_page_with_text_keeps_the_document() {
        let pages = [text_page("Cover page"), PICTURE_PAGE.to_string()];
        let markdown = pdf_to_markdown(&pdf("cover.pdf", &pages)).unwrap();
        assert!(markdown.contains("Cover page"), "{markdown:?}");
    }

    #[test]
    fn a_file_that_is_no_pdf_is_an_error() {
        let path = temp_file("broken.pdf");
        std::fs::write(&path, "%PDF-1.7\nnot really\n").unwrap();
        assert!(pdf_to_markdown(&path).is_err());
    }
}
