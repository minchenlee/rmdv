//! Export a Markdown document as one self-contained HTML file.
//!
//! The page is built from rmdv's own document model (`parser::parse`), so it
//! shows what the reader shows: callouts, toggles, footnotes, wikilinks,
//! highlights, syntax colors, and Mermaid / Graphviz / display-math blocks
//! rendered to inline SVG by the same renderers the app uses.
//!
//! Self-contained means: styles are inline, there is no script, and local
//! images are embedded as `data:` URLs. Remote images stay as `<img>` links
//! unless `offline` is set, in which case they become plain links and the page
//! makes no network request at all. The page follows the reader's
//! light/dark system setting.

use crate::ast::{Block, DiagramKind, HlSpan, HlStyle, Inline, ListItem};
use crate::diagram::render_blocking;
use crate::theme::{Palette, SyntaxPalette};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Local images larger than this are linked instead of embedded.
pub const MAX_EMBED_BYTES: u64 = 16 * 1024 * 1024;

const DIAGRAM_FONT: &str =
    "-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif";

#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// The folder relative image paths and links resolve against (the
    /// document's own folder). `None` leaves relative images as links.
    pub base_dir: Option<PathBuf>,
    /// The page `<title>`. Defaults to the first heading.
    pub title: Option<String>,
    /// The title when the document has no heading (the file name).
    pub fallback_title: Option<String>,
    /// Never reference a remote resource: remote images become links.
    pub offline: bool,
}

/// Render `src` (Markdown) to a complete HTML document.
pub fn to_html(src: &str, opts: &ExportOptions) -> String {
    let (blocks, _) = crate::parser::parse(src);
    let blocks: Vec<Block> = blocks.into_iter().map(|(_, b)| b).collect();
    let title = opts
        .title
        .clone()
        .or_else(|| first_heading(&blocks))
        .or_else(|| opts.fallback_title.clone())
        .unwrap_or_else(|| "Document".to_string());
    let mut w = Writer {
        out: String::with_capacity(src.len() * 2),
        opts,
    };
    for b in &blocks {
        w.block(b);
    }
    let mut page = String::with_capacity(w.out.len() + 8192);
    page.push_str("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    page.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    page.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
    page.push_str(concat!(
        "<meta name=\"generator\" content=\"rmdv ",
        env!("CARGO_PKG_VERSION"),
        "\">\n"
    ));
    if opts.offline {
        // Belt and braces: even an `<img>` written by hand in the Markdown
        // cannot reach the network.
        page.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n");
    }
    let _ = writeln!(page, "<title>{}</title>", esc(&title));
    page.push_str("<style>\n");
    page.push_str(&stylesheet());
    page.push_str("</style>\n</head>\n<body>\n<main class=\"rmdv\">\n");
    page.push_str(&w.out);
    page.push_str("</main>\n</body>\n</html>\n");
    page
}

/// The output path `rmdv export notes.md` picks: `notes.html` beside it.
pub fn default_output(input: &Path) -> PathBuf {
    input.with_extension("html")
}

fn first_heading(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| match b {
        Block::Heading { inlines, .. } => {
            let t = plain(inlines);
            (!t.trim().is_empty()).then(|| t.trim().to_string())
        }
        _ => None,
    })
}

fn plain(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for i in inlines {
        match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math { text: t, .. } => s.push_str(t),
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Highlight(c) => {
                s.push_str(&plain(c))
            }
            Inline::Link { children, .. } => s.push_str(&plain(children)),
        }
    }
    s
}

struct Writer<'a> {
    out: String,
    opts: &'a ExportOptions,
}

impl Writer<'_> {
    fn block(&mut self, b: &Block) {
        match b {
            Block::Heading { level, id, inlines } => {
                let l = (*level).clamp(1, 6);
                let _ = write!(self.out, "<h{l} id=\"{}\">", esc(id));
                self.inlines(inlines);
                let _ = writeln!(self.out, "</h{l}>");
            }
            Block::Paragraph(inlines) => {
                self.out.push_str("<p>");
                self.inlines(inlines);
                self.out.push_str("</p>\n");
            }
            Block::CodeBlock { lang, code, spans } => self.code_block(lang.as_deref(), code, spans),
            Block::Blockquote(blocks) => {
                self.out.push_str("<blockquote>\n");
                for b in blocks {
                    self.block(b);
                }
                self.out.push_str("</blockquote>\n");
            }
            Block::List { ordered, items } => self.list(*ordered, items),
            Block::Table { headers, rows } => {
                self.out
                    .push_str("<div class=\"table\"><table>\n<thead><tr>");
                for h in headers {
                    self.out.push_str("<th>");
                    self.inlines(h);
                    self.out.push_str("</th>");
                }
                self.out.push_str("</tr></thead>\n<tbody>\n");
                for row in rows {
                    self.out.push_str("<tr>");
                    for cell in row {
                        self.out.push_str("<td>");
                        self.inlines(cell);
                        self.out.push_str("</td>");
                    }
                    self.out.push_str("</tr>\n");
                }
                self.out.push_str("</tbody></table></div>\n");
            }
            Block::Image { url, alt, link } => {
                self.out.push_str("<p class=\"image\">");
                if let Some(link) = link {
                    let _ = write!(self.out, "<a href=\"{}\">", esc(&self.href(link)));
                }
                self.image(url, alt);
                if link.is_some() {
                    self.out.push_str("</a>");
                }
                self.out.push_str("</p>\n");
            }
            Block::Diagram { kind, source, .. } => self.diagram(kind, source),
            Block::Rule => self.out.push_str("<hr>\n"),
            Block::Callout {
                kind,
                title,
                blocks,
                fold,
            } => self.callout(kind, title, blocks, *fold),
        }
    }

    fn list(&mut self, ordered: bool, items: &[ListItem]) {
        let tag = if ordered { "ol" } else { "ul" };
        let tasks = items.iter().any(|i| i.task.is_some());
        if tasks {
            let _ = writeln!(self.out, "<{tag} class=\"tasks\">");
        } else {
            let _ = writeln!(self.out, "<{tag}>");
        }
        for item in items {
            match item.task {
                Some(done) => {
                    let _ = write!(
                        self.out,
                        "<li class=\"task\"><input type=\"checkbox\" disabled{}> ",
                        if done { " checked" } else { "" }
                    );
                }
                None => self.out.push_str("<li>"),
            }
            // A tight item's lone paragraph reads better without the <p> gap.
            if let [Block::Paragraph(inlines)] = item.blocks.as_slice() {
                self.inlines(inlines);
            } else {
                self.out.push('\n');
                for b in &item.blocks {
                    self.block(b);
                }
            }
            self.out.push_str("</li>\n");
        }
        let _ = writeln!(self.out, "</{tag}>");
    }

    fn callout(&mut self, kind: &str, title: &[Inline], blocks: &[Block], fold: Option<bool>) {
        if kind == "footnote" {
            let label = plain(title);
            let _ = write!(
                self.out,
                "<div class=\"footnote\" id=\"{}\"><span class=\"footnote-label\">{}</span>",
                esc(&format!("^{label}")),
                esc(&label)
            );
            for b in blocks {
                self.block(b);
            }
            self.out.push_str("</div>\n");
            return;
        }
        let class = css_ident(kind);
        let heading = if title.is_empty() {
            vec![Inline::Text(crate::compat::callout_default_title(kind))]
        } else {
            title.to_vec()
        };
        // `details` toggles and foldable callouts fold; the rest are boxes.
        let foldable = fold.is_some() || kind == "details";
        if foldable {
            let open = if fold == Some(true) { "" } else { " open" };
            let _ = write!(self.out, "<details class=\"callout callout-{class}\"{open}><summary class=\"callout-title\">");
            self.inlines(&heading);
            self.out
                .push_str("</summary>\n<div class=\"callout-body\">\n");
            for b in blocks {
                self.block(b);
            }
            self.out.push_str("</div></details>\n");
        } else {
            let _ = write!(self.out, "<div class=\"callout callout-{class}\">");
            if kind != "aside" {
                self.out.push_str("<div class=\"callout-title\">");
                self.inlines(&heading);
                self.out.push_str("</div>");
            }
            self.out.push_str("\n<div class=\"callout-body\">\n");
            for b in blocks {
                self.block(b);
            }
            self.out.push_str("</div></div>\n");
        }
    }

    fn code_block(&mut self, lang: Option<&str>, code: &str, spans: &[HlSpan]) {
        let computed;
        let spans = if spans.is_empty() {
            computed = lang
                .map(|l| crate::highlight::highlight(l, code))
                .unwrap_or_default();
            &computed[..]
        } else {
            spans
        };
        match lang {
            Some(l) if !l.is_empty() => {
                let _ = write!(self.out, "<pre><code class=\"language-{}\">", esc(l));
            }
            _ => self.out.push_str("<pre><code>"),
        }
        let mut at = 0;
        for span in spans {
            let (s, e) = (span.range.start, span.range.end);
            if s < at
                || e > code.len()
                || s >= e
                || !code.is_char_boundary(s)
                || !code.is_char_boundary(e)
            {
                continue;
            }
            self.out.push_str(&esc(&code[at..s]));
            match hl_class(span.style) {
                Some(c) => {
                    let _ = write!(self.out, "<span class=\"{c}\">{}</span>", esc(&code[s..e]));
                }
                None => self.out.push_str(&esc(&code[s..e])),
            }
            at = e;
        }
        self.out.push_str(&esc(&code[at..]));
        self.out.push_str("</code></pre>\n");
    }

    fn diagram(&mut self, kind: &DiagramKind, source: &str) {
        let palette = Palette::GITHUB_LIGHT;
        match render_blocking(kind.clone(), source, &palette, DIAGRAM_FONT) {
            Ok(svg) => {
                let svg = strip_xml_prolog(&svg);
                match kind {
                    // Math follows the text color, so it reads in dark mode.
                    DiagramKind::Math => {
                        let svg = svg.replace(&color_hex(palette.fg), "currentColor");
                        let _ = writeln!(self.out, "<div class=\"math\">{svg}</div>");
                    }
                    _ => {
                        let _ = writeln!(self.out, "<figure class=\"diagram\">{svg}</figure>");
                    }
                }
            }
            Err(e) => {
                let lang = match kind {
                    DiagramKind::Mermaid => "mermaid",
                    DiagramKind::Dot => "dot",
                    DiagramKind::Math => "math",
                };
                let _ = writeln!(
                    self.out,
                    "<pre class=\"diagram-error\" title=\"{}\"><code class=\"language-{lang}\">{}</code></pre>",
                    esc(&e),
                    esc(source)
                );
            }
        }
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for i in inlines {
            self.inline(i);
        }
    }

    fn inline(&mut self, i: &Inline) {
        match i {
            Inline::Text(t) => {
                // Soft and hard breaks arrive as "\n" text.
                let mut first = true;
                for line in t.split('\n') {
                    if !first {
                        self.out.push_str("<br>\n");
                    }
                    first = false;
                    self.out.push_str(&esc(line));
                }
            }
            // Inline math: its reading set in math italic, in a math font,
            // with the TeX kept as a tooltip.
            Inline::Math { tex, shown, .. } => {
                self.out.push_str("<span class=\"imath\" title=\"");
                self.out.push_str(&esc(tex));
                self.out.push_str("\">");
                self.out.push_str(&esc(shown));
                self.out.push_str("</span>");
            }
            Inline::Code(c) => {
                let _ = write!(self.out, "<code>{}</code>", esc(c));
            }
            Inline::Emph(c) => self.wrap("em", c),
            Inline::Strong(c) => self.wrap("strong", c),
            Inline::Strike(c) => self.wrap("del", c),
            Inline::Highlight(c) => self.wrap("mark", c),
            Inline::Link { url, children } => {
                let href = self.href(url);
                let _ = write!(self.out, "<a href=\"{}\">", esc(&href));
                self.inlines(children);
                self.out.push_str("</a>");
            }
        }
    }

    fn wrap(&mut self, tag: &str, c: &[Inline]) {
        let _ = write!(self.out, "<{tag}>");
        self.inlines(c);
        let _ = write!(self.out, "</{tag}>");
    }

    /// A link target as the browser should see it. Wikilinks become relative
    /// links to the note's `.md` file.
    fn href(&self, url: &str) -> String {
        if let Some(target) = url.strip_prefix(crate::compat::WIKI_SCHEME) {
            let (path, frag) = match target.split_once('#') {
                Some((p, f)) => (p, Some(f)),
                None => (target, None),
            };
            let mut s = if path.is_empty() {
                String::new()
            } else if Path::new(path).extension().is_some() {
                encode_path(path)
            } else {
                encode_path(&format!("{path}.md"))
            };
            if let Some(f) = frag {
                s.push('#');
                s.push_str(&crate::parser::slugify(f));
            }
            return s;
        }
        if is_unsafe_scheme(url) {
            return "#".to_string();
        }
        url.to_string()
    }

    fn image(&mut self, url: &str, alt: &str) {
        if is_remote(url) {
            if self.opts.offline {
                let label = if alt.is_empty() { url } else { alt };
                let _ = write!(
                    self.out,
                    "<a class=\"image-offline\" href=\"{}\">[image: {}]</a>",
                    esc(url),
                    esc(label)
                );
            } else {
                let _ = write!(
                    self.out,
                    "<img src=\"{}\" alt=\"{}\" loading=\"lazy\">",
                    esc(url),
                    esc(alt)
                );
            }
            return;
        }
        if url.starts_with("data:") {
            let _ = write!(self.out, "<img src=\"{}\" alt=\"{}\">", esc(url), esc(alt));
            return;
        }
        match self.embed_local(url) {
            Some(data) => {
                let _ = write!(self.out, "<img src=\"{data}\" alt=\"{}\">", esc(alt));
            }
            None => {
                let src = self.href(url);
                let _ = write!(self.out, "<img src=\"{}\" alt=\"{}\">", esc(&src), esc(alt));
            }
        }
    }

    fn embed_local(&self, url: &str) -> Option<String> {
        let path = local_image_path(url, self.opts.base_dir.as_deref())?;
        let mime = image_mime(&path)?;
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MAX_EMBED_BYTES {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        Some(format!("data:{mime};base64,{}", base64(&bytes)))
    }
}

fn local_image_path(url: &str, base: Option<&Path>) -> Option<PathBuf> {
    if let Some(target) = url.strip_prefix(crate::compat::WIKI_SCHEME) {
        return Some(base?.join(target));
    }
    let url = url.split(['#', '?']).next().unwrap_or(url);
    let decoded = crate::compat::percent_decoded(url);
    let p = Path::new(decoded.as_ref());
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    let p = p.strip_prefix("file://").unwrap_or(p);
    Some(base?.join(p))
}

fn image_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

fn is_remote(url: &str) -> bool {
    let l = url.trim_start().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("//")
}

fn is_unsafe_scheme(url: &str) -> bool {
    let l: String = url
        .trim_start()
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
        .collect::<String>()
        .to_ascii_lowercase();
    l.starts_with("javascript:") || l.starts_with("vbscript:") || l.starts_with("data:text/html")
}

fn encode_path(p: &str) -> String {
    let mut s = String::with_capacity(p.len());
    for c in p.chars() {
        match c {
            ' ' => s.push_str("%20"),
            '#' => s.push_str("%23"),
            '?' => s.push_str("%3F"),
            '%' => s.push_str("%25"),
            _ => s.push(c),
        }
    }
    s
}

fn css_ident(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn strip_xml_prolog(svg: &str) -> &str {
    let s = svg.trim_start();
    if s.starts_with("<?xml") {
        if let Some(end) = s.find("?>") {
            return s[end + 2..].trim_start();
        }
    }
    s
}

fn hl_class(style: HlStyle) -> Option<&'static str> {
    Some(match style {
        HlStyle::Plain => return None,
        HlStyle::Keyword => "hl-kw",
        HlStyle::Type => "hl-ty",
        HlStyle::Function => "hl-fn",
        HlStyle::String => "hl-str",
        HlStyle::Number => "hl-num",
        HlStyle::Comment => "hl-com",
        HlStyle::Operator => "hl-op",
        HlStyle::Constant => "hl-const",
        HlStyle::Variable => "hl-var",
        HlStyle::Punctuation => "hl-punct",
    })
}

/// Escape text for HTML element content and double-quoted attributes.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

fn color_hex(c: iced::Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A CSS color, keeping translucency (`rgba(...)`) where the palette has it.
fn css_color(c: iced::Color) -> String {
    let [r, g, b, a] = c.into_rgba8();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r},{g},{b},{:.3})", c.a)
    }
}

fn palette_vars(p: &Palette) -> String {
    let SyntaxPalette {
        keyword,
        type_,
        function,
        string,
        number,
        comment,
        operator,
        constant,
        variable,
        punctuation,
    } = p.syntax;
    format!(
        "--bg:{};--fg:{};--muted:{};--accent:{};--code-bg:{};--code-border:{};--rule:{};--mark:{};\
         --kw:{};--ty:{};--fn:{};--str:{};--num:{};--com:{};--op:{};--const:{};--var:{};--punct:{};",
        css_color(p.bg),
        css_color(p.fg),
        css_color(p.muted),
        css_color(p.accent),
        css_color(p.code_bg),
        css_color(p.code_border),
        css_color(p.rule),
        css_color(p.match_bg),
        css_color(keyword),
        css_color(type_),
        css_color(function),
        css_color(string),
        css_color(number),
        css_color(comment),
        css_color(operator),
        css_color(constant),
        css_color(variable),
        css_color(punctuation),
    )
}

fn stylesheet() -> String {
    format!(
        ":root{{{light}}}\n@media (prefers-color-scheme: dark){{:root{{{dark}}}}}\n{BASE_CSS}",
        light = palette_vars(&Palette::GITHUB_LIGHT),
        dark = palette_vars(&Palette::GITHUB_DARK),
    )
}

const BASE_CSS: &str = r#"*{box-sizing:border-box}
html{background:var(--bg);color:var(--fg)}
body{margin:0;font:16px/1.65 -apple-system,BlinkMacSystemFont,"Segoe UI","Noto Sans","PingFang TC","Hiragino Sans","Microsoft JhengHei",Helvetica,Arial,sans-serif;-webkit-text-size-adjust:100%}
.rmdv{max-width:46rem;margin:0 auto;padding:3rem 1.5rem 5rem;overflow-wrap:break-word}
h1,h2,h3,h4,h5,h6{line-height:1.25;margin:1.8em 0 .6em;font-weight:650}
h1{font-size:2em;margin-top:0}h2{font-size:1.5em;padding-bottom:.25em;border-bottom:1px solid var(--rule)}
h3{font-size:1.25em}h4{font-size:1.05em}h5,h6{font-size:.95em;color:var(--muted)}
p,ul,ol,blockquote,pre,.table,figure,.callout,.math{margin:0 0 1em}
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}
ul,ol{padding-left:1.6em}li{margin:.2em 0}li>ul,li>ol{margin:.2em 0}
ul.tasks{list-style:none;padding-left:.4em}li.task>input{margin:0 .45em 0 0;vertical-align:-.1em}
blockquote{padding:0 1em;color:var(--muted);border-left:.25em solid var(--rule)}
code{font:.88em/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;background:var(--code-bg);border:1px solid var(--code-border);border-radius:5px;padding:.1em .35em}
pre{background:var(--code-bg);border:1px solid var(--code-border);border-radius:8px;padding:.9em 1.1em;overflow:auto}
pre code{background:none;border:0;padding:0;font-size:.85em}
hr{border:0;border-top:1px solid var(--rule);margin:2em 0}
mark{background:var(--mark);color:inherit;border-radius:3px;padding:0 .15em}
img{max-width:100%;height:auto;border-radius:6px}
.table{overflow-x:auto}
table{border-collapse:collapse;min-width:50%}
th,td{border:1px solid var(--rule);padding:.4em .8em;text-align:left;vertical-align:top}
th{background:var(--code-bg);font-weight:600}
figure.diagram{margin:0 0 1em;padding:1em;background:#fff;border:1px solid var(--code-border);border-radius:8px;overflow:auto;text-align:center}
figure.diagram svg{max-width:100%;height:auto}
.math{overflow-x:auto;text-align:center}.math svg{max-width:100%;height:auto}
.imath{font-family:"Latin Modern Math","STIX Two Math","Cambria Math",math,serif;font-size:1.1em;white-space:nowrap}
.callout{border:1px solid var(--code-border);border-left:4px solid var(--accent);border-radius:8px;padding:.6em 1em;background:var(--code-bg)}
.callout-title{font-weight:600;margin-bottom:.3em}
summary.callout-title{cursor:pointer}
.callout-body>:last-child{margin-bottom:0}
.callout-warning,.callout-caution,.callout-attention{border-left-color:#d4a72c}
.callout-danger,.callout-error,.callout-bug,.callout-failure{border-left-color:#cf222e}
.callout-tip,.callout-success,.callout-check,.callout-done{border-left-color:#1a7f37}
.callout-important,.callout-example{border-left-color:#8250df}
.callout-quote,.callout-cite,.callout-aside{border-left-color:var(--rule)}
.footnote{font-size:.9em;color:var(--muted);display:flex;gap:.6em;border-top:1px solid var(--rule);padding-top:.5em;margin-top:1.5em}
.footnote+.footnote{border-top:0;margin-top:0}
.footnote-label{font-weight:600}.footnote>p{margin:0}
.image-offline{color:var(--muted)}
.hl-kw{color:var(--kw)}.hl-ty{color:var(--ty)}.hl-fn{color:var(--fn)}.hl-str{color:var(--str)}.hl-num{color:var(--num)}
.hl-com{color:var(--com);font-style:italic}.hl-op{color:var(--op)}.hl-const{color:var(--const)}.hl-var{color:var(--var)}.hl-punct{color:var(--punct)}
@media print{html{background:#fff;color:#000}.rmdv{max-width:none;padding:0}pre,figure,.callout{break-inside:avoid}}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn export(src: &str) -> String {
        to_html(src, &ExportOptions::default())
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn page_is_standalone_and_titled_by_first_heading() {
        let html = export("# Hello & World\n\nSome *text* and **bold**.\n");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<title>Hello &amp; World</title>"));
        assert!(html.contains("<em>text</em>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("<link"));
    }

    #[test]
    fn raw_text_is_escaped() {
        let html = export("a <script>alert(1)</script> b\n\n`<b>`\n");
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("<code>&lt;b&gt;</code>"));
    }

    #[test]
    fn javascript_links_are_neutralised() {
        let html = export("[x](javascript:alert(1))\n");
        assert!(html.contains("<a href=\"#\">x</a>"));
    }

    #[test]
    fn tables_tasks_and_callouts_render() {
        let html = export(
            "| a | b |\n| - | - |\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n\n> [!warning] Careful\n> Body\n",
        );
        assert!(html.contains("<th>a</th>"));
        assert!(html.contains("<td>2</td>"));
        assert!(html.contains("<input type=\"checkbox\" disabled checked> done"));
        assert!(html.contains("callout-warning"));
        assert!(html.contains("Careful"));
    }

    #[test]
    fn code_is_highlighted_with_classes() {
        let html = export("```rust\nfn main() { let x = 1; }\n```\n");
        assert!(html.contains("class=\"language-rust\""));
        assert!(html.contains("<span class=\"hl-kw\">fn</span>"));
    }

    #[test]
    fn mermaid_and_math_become_inline_svg() {
        let html = export("```mermaid\ngraph TD\n  A-->B\n```\n\n$$\nx^2\n$$\n");
        assert!(html.contains("<figure class=\"diagram\"><svg"), "{html}");
        assert!(html.contains("<div class=\"math\"><svg"));
    }

    #[test]
    fn wikilinks_point_at_md_files() {
        let html = export("See [[My Note]].\n");
        assert!(html.contains("href=\"My%20Note.md\""), "{html}");
    }

    #[test]
    fn local_images_are_embedded_and_remote_ones_blocked_offline() {
        let dir = std::env::temp_dir().join(format!("rmdv-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pic.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();
        let src = "![local](pic.png)\n\n![remote](https://example.com/a.png)\n";
        let online = to_html(
            src,
            &ExportOptions {
                base_dir: Some(dir.clone()),
                ..Default::default()
            },
        );
        assert!(online.contains("src=\"data:image/png;base64,"));
        assert!(online.contains("<img src=\"https://example.com/a.png\""));
        let offline = to_html(
            src,
            &ExportOptions {
                base_dir: Some(dir.clone()),
                offline: true,
                ..Default::default()
            },
        );
        assert!(offline.contains("src=\"data:image/png;base64,"));
        assert!(!offline.contains("<img src=\"https://"));
        assert!(offline.contains("Content-Security-Policy"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn footnotes_link_to_their_definition() {
        let html = export("Text[^1].\n\n[^1]: The note.\n");
        assert!(html.contains("href=\"#^1\""));
        assert!(html.contains("id=\"^1\""));
    }
}
