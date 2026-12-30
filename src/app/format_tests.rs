//! Files that are not Markdown: web pages, text, code and images.

use super::*;
use crate::ast::Inline;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rmdv-formats-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(d).unwrap()
}

/// The app with the file `name` opened the way a click opens it.
fn open(dir: &Path, name: &str, bytes: &[u8]) -> App {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let mut app = App::default();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let loaded = runtime.block_on(load_file(path)).unwrap();
    let _ = app.update(Message::FileLoaded(Ok(loaded)));
    app
}

#[test]
fn code_and_text_show_as_they_stand() {
    let dir = dir("verbatim");
    let code = "def f():\n    \"\"\"# not a heading\"\"\"\n    return __name__\n";
    let app = open(&dir, "a.py", code.as_bytes());
    assert_eq!(app.view_only, Some(ViewOnly::Code));
    let [(
        _,
        Block::CodeBlock {
            code: shown, spans, ..
        },
    )] = &app.ast[..]
    else {
        panic!("one block of code: {:?}", app.ast);
    };
    assert_eq!(shown, code);
    assert!(!spans.is_empty(), "colored as Python");
    assert!(app.outline_sections.is_empty());
    let pieces = app.data_colors(code, &app.palette);
    let drawn: String = pieces.iter().map(|(r, _)| &code[r.clone()]).collect();
    assert_eq!(drawn, code);
    assert!(pieces.iter().any(|(_, color)| *color != app.palette.fg));

    let text = "1. not a list\n\n# not a heading\n    kept\n";
    let app = open(&dir, "a.txt", text.as_bytes());
    assert!(
        matches!(&app.ast[..], [(_, Block::CodeBlock { code, .. })] if code == text),
        "{:?}",
        app.ast
    );
    assert!(app.rich.doc.is_none(), "not on the Markdown page");
}

#[test]
fn text_is_edited_as_source_and_code_is_not() {
    let dir = dir("edit");
    let mut text = open(&dir, "a.txt", b"hello\n");
    let _ = text.enter_source_view();
    assert!(text.editor.is_some());
    for name in ["a.rs", "a.html", "a.png"] {
        let mut app = open(&dir, name, b"<p>fn main() {}</p>\n");
        let _ = app.enter_source_view();
        assert!(app.editor.is_none(), "{name}");
        let _ = app.update(Message::SaveFile);
        let left = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(left, b"<p>fn main() {}</p>\n", "{name}");
    }
}

#[test]
fn a_page_shows_its_content_and_links_lead_into_it() {
    let dir = dir("page");
    let html = "<!DOCTYPE html>\n<html><head><title>T</title>\n<style>p { a: b }</style></head>\n\
                <body>\n<h1>Report</h1>\n<p>One <b>two</b></p>\n\n\
                <h2 id=\"money\">Costs in $</h2>\n<ul><li>a</li></ul>\n</body></html>\n";
    let app = open(&dir, "a.html", html.as_bytes());
    assert_eq!(app.view_only, Some(ViewOnly::Html));
    assert_eq!(app.ast.len(), 4, "{:?}", app.ast);
    assert_eq!(app.block_lines, vec![5, 6, 8, 9]);
    assert_eq!(app.fragment_line("money"), Some(8));
    assert_eq!(app.fragment_line("report"), Some(5));
    assert_eq!(app.fragment_line("nowhere"), None);

    let minified = "<h2>Part</h2><p>text</p>".repeat(100) + "<h2 id=end>End</h2>";
    let app = open(&dir, "min.html", minified.as_bytes());
    let line = app.fragment_line("end").unwrap();
    let (block, _) = app.spot_of_line(line).unwrap();
    assert_eq!(block, app.ast.len() - 1);
    assert_eq!(app.view_only, Some(ViewOnly::Html));

    let links = b"<a href='#x'>1</a> <a href='#y'>2</a> <a href=/about>3</a><p id=x>";
    let app = open(&dir, "links.html", links);
    assert_eq!(app.broken_links, HashSet::from(["#y".to_string()]));

    let app = open(&dir, "b.html", b"<div id=app></div><script>go()</script>");
    assert!(
        matches!(&app.ast[..], [(_, Block::Paragraph(p))]
            if matches!(&p[..], [Inline::Text(t)] if t.contains("Default App"))),
        "a page without text says so: {:?}",
        app.ast
    );
}

#[test]
fn an_image_file_opens_as_its_picture() {
    let dir = dir("image");
    let png = include_bytes!("../../assets/icon.png");
    let mut app = open(&dir, "圖 (1).png", png);
    assert_eq!(app.view_only, Some(ViewOnly::Image));
    let [(_, Block::Image { url, .. })] = &app.ast[..] else {
        panic!("one image: {:?}", app.ast);
    };
    let key = local_image_key(url, app.file.as_deref()).unwrap();
    assert_eq!(Path::new(&key), dir.join("圖 (1).png"));
    assert!(matches!(
        app.image_cache.get(&key),
        Some(ImageState::Loading)
    ));
    assert_eq!(app.source_chars, 0, "a picture has no words");

    // Opened again, it is read again; the picture stays meanwhile.
    let _ = app.update(Message::ImageFetched(key.clone(), Ok(png.to_vec())));
    assert_eq!(app.prime_document_images().len(), 1);
    assert!(matches!(
        app.image_cache.get(&key),
        Some(ImageState::Loaded(_))
    ));
}

#[test]
fn an_older_read_of_an_image_does_not_replace_a_newer_one() {
    let dir = dir("image-reads");
    let png = include_bytes!("../../assets/icon.png");
    let mut app = open(&dir, "a.png", png);
    let key = dir.join("a.png").to_string_lossy().into_owned();
    let older = app.pending_image_reads[&key];
    let _ = app.read_image(key.clone());
    let newer = app.pending_image_reads[&key];
    assert_ne!(older, newer);
    let mut read = |generation, bytes: &[u8]| {
        let _ = app.update(Message::LocalImageRead {
            key: key.clone(),
            generation,
            result: Ok(bytes.to_vec()),
        });
        matches!(
            app.image_cache.get(&key),
            Some(ImageState::LoadedSvg { .. })
        )
    };
    assert!(read(newer, b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
    assert!(read(older, png), "the newer picture stays");
}

#[test]
fn the_folder_preview_shows_each_kind() {
    let blocks = |name: &str, source: &str| match parse_full_mindmap_preview_blocking(
        PathBuf::from(name),
        source.into(),
    ) {
        FullMindmapPreview::Document { blocks, .. } => blocks,
        _ => panic!("{name} is a document"),
    };
    assert!(matches!(
        &blocks("a.rs", "fn main() {}")[..],
        [(_, Block::CodeBlock { spans, .. })] if !spans.is_empty()
    ));
    assert!(matches!(
        &blocks("a.html", "<h1>Hi</h1>")[..],
        [(_, Block::Heading { .. })]
    ));
    assert!(matches!(
        &blocks("a.png", "![](a.png)\n")[..],
        [(_, Block::Image { .. })]
    ));
}

#[test]
fn the_mindmap_of_code_is_the_file_alone() {
    let dir = dir("map");
    let mut app = open(&dir, "a.json.rs", b"{\"a\": 1}");
    let _ = app.update(Message::ToggleMindmap);
    let (nodes, ..) = app.mindmap_layout();
    assert_eq!(nodes.len(), 1);
}
