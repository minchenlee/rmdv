//! Reads a real PDF through PDFium. Ignored by default, because it needs the
//! PDFium library, which a build restored from a cache may not have:
//!
//! `PDFIUM_LIB_PATH=<folder of the library> cargo test --test pdf -- --ignored`
#![cfg(feature = "pdf")]

/// A one-page PDF that says `text`.
fn pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = "%PDF-1.4\n".to_string();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        out += &format!("{offset:010} 00000 n \n");
    }
    out += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

/// The path goes through as the app gives it: resolved (`\\?\` on Windows),
/// with spaces and Chinese in it.
#[test]
#[ignore = "needs the PDFium library"]
fn a_pdf_with_a_chinese_name_is_read() {
    let dir = std::env::temp_dir().join(format!("rmdv-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("季度 報告.pdf");
    std::fs::write(&file, pdf("Hello from a PDF")).unwrap();
    let read = rmdv::pdf::pdf_to_markdown(&file.canonicalize().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    let text = read.unwrap();
    assert!(text.contains("Hello from a PDF"), "{text:?}");
}
