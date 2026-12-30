//! Which files rmdv opens, and as what.
//!
//! Anything without a format of its own is read as Markdown: rmdv has always
//! opened a file named on the command line, whatever its extension.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `.md`, `.mdx`, and every file no other format claims.
    Markdown,
    Tex,
    /// JSON, YAML and TOML, by language.
    Data(&'static str),
    Csv,
    Pdf,
    /// A web page: its text is shown, without its styles and scripts.
    Html,
    /// `.txt` and `.log`: shown as written, never read as Markdown.
    Text,
    /// Source code; the name `highlight` knows its language by, if any.
    Code(Option<&'static str>),
    /// An image rmdv can draw.
    Image,
}

impl Format {
    pub fn of(path: &Path) -> Self {
        Self::known(path).unwrap_or(Self::Markdown)
    }

    /// `None` for a file that would only be tried as Markdown.
    fn known(path: &Path) -> Option<Self> {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            // A name that starts with a dot has no extension.
            return Self::named(path.file_name()?.to_str()?);
        };
        Some(match ext.to_ascii_lowercase().as_str() {
            "md" | "markdown" | "mdown" | "mkdn" | "mkd" | "mdx" => Self::Markdown,
            "tex" => Self::Tex,
            "json" => Self::Data("json"),
            "yaml" | "yml" => Self::Data("yaml"),
            "toml" => Self::Data("toml"),
            "csv" => Self::Csv,
            "pdf" => Self::Pdf,
            "html" | "htm" | "xhtml" => Self::Html,
            "txt" | "text" | "log" => Self::Text,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => Self::Image,
            ext => Self::Code(code(ext)?),
        })
    }

    /// Files known by their whole name.
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "Makefile" | "makefile" | "GNUmakefile" | "Dockerfile" | "Containerfile"
            | "Justfile" | "justfile" | "Gemfile" | "Rakefile" | "Jenkinsfile" => Self::Code(None),
            _ => return None,
        })
    }

    /// Shown as it stands in the file, as one block of monospaced text.
    pub fn is_verbatim(self) -> bool {
        matches!(self, Self::Data(_) | Self::Text | Self::Code(_))
    }
}

/// The language of code files with extension `ext`: `None` when they are not
/// code, `Some(None)` when they are shown without colors.
fn code(ext: &str) -> Option<Option<&'static str>> {
    Some(match ext {
        "rs" => Some("rust"),
        "py" | "pyi" | "pyw" => Some("python"),
        "js" | "jsx" | "mjs" | "cjs" => Some("js"),
        "ts" | "tsx" | "mts" | "cts" => Some("ts"),
        "go" => Some("go"),
        "c" | "h" => Some("c"),
        "cpp" | "cc" | "cxx" | "hpp" | "hxx" | "hh" => Some("cpp"),
        "java" => Some("java"),
        "sql" => Some("sql"),
        "sh" | "bash" | "zsh" => Some("bash"),
        "jsonl" | "ndjson" | "jsonc" | "json5" => Some("json"),
        "bat" | "cfg" | "clj" | "cmake" | "cmd" | "conf" | "cs" | "css" | "dart" | "diff"
        | "erl" | "ex" | "exs" | "fish" | "fs" | "gradle" | "graphql" | "groovy" | "hs" | "ini"
        | "jl" | "kt" | "kts" | "less" | "lua" | "m" | "ml" | "mm" | "nim" | "nix" | "patch"
        | "php" | "pl" | "properties" | "proto" | "ps1" | "r" | "rb" | "sass" | "scala"
        | "scss" | "svelte" | "swift" | "tf" | "vim" | "vue" | "xml" | "zig" => None,
        _ => return None,
    })
}

/// Whether rmdv shows the file at `path` itself instead of leaving it to
/// another app: what a link opens in a tab and the file chooser offers.
///
/// Wider than [`crate::picker::is_markdown_path`], the documents that the
/// sidebar, ⌘P and the folder search list: a project's code and images
/// would bury its notes there.
pub fn opens(path: &Path) -> bool {
    match Format::known(path) {
        Some(Format::Pdf) => cfg!(feature = "pdf"),
        known => known.is_some(),
    }
}

/// The document an image file is shown as: Markdown with that one image.
pub fn image_document(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut url = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("![]({url})\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str) -> Format {
        Format::of(Path::new(name))
    }

    #[test]
    fn files_are_told_apart_by_extension_in_any_case() {
        assert_eq!(of("a.mdx"), Format::Markdown);
        assert_eq!(of("a.HTM"), Format::Html);
        assert_eq!(of("server.log"), Format::Text);
        assert_eq!(of("a.tsx"), Format::Code(Some("ts")));
        assert_eq!(of("a.css"), Format::Code(None));
        assert_eq!(of("a.PNG"), Format::Image);
        assert_eq!(of("src/Makefile"), Format::Code(None));
        assert_eq!(of("a.yml"), Format::Data("yaml"));
    }

    #[test]
    fn unknown_files_are_tried_as_markdown_but_not_offered() {
        for name in ["README", "notes.xyz", ".gitignore", "a.docx"] {
            assert_eq!(of(name), Format::Markdown, "{name}");
            assert!(!opens(Path::new(name)), "{name}");
        }
        assert!(opens(Path::new("a.py")) && opens(Path::new("a.md")));
        assert_eq!(opens(Path::new("a.pdf")), cfg!(feature = "pdf"));
    }

    #[test]
    fn every_language_named_here_has_colors() {
        for ext in [
            "rs", "py", "js", "ts", "go", "c", "cpp", "java", "sql", "sh", "jsonl",
        ] {
            let Some(Some(lang)) = code(ext) else {
                panic!("{ext} has no language");
            };
            assert!(crate::highlight::knows(lang), "{lang}");
        }
    }

    #[test]
    fn an_image_file_is_a_document_with_that_image() {
        let doc = image_document(Path::new("/tmp/圖 (1).png"));
        assert_eq!(doc, "![](%E5%9C%96%20%281%29.png)\n");
        let (blocks, _) = crate::parser::parse(&doc);
        assert!(
            matches!(&blocks[..], [(_, crate::ast::Block::Image { url, .. })]
                if crate::compat::percent_decoded(url) == "圖 (1).png")
        );
    }
}
