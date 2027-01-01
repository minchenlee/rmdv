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

use crate::ast::{Align, Block, DiagramKind, HlSpan, HlStyle, Inline, InlineTag, ListItem};
use crate::diagram::render_blocking;
use crate::print::{Paper, PaperSize};
use crate::theme::{Palette, ReadingWidth, SyntaxPalette, Typography};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Local images larger than this are linked instead of embedded.
pub const MAX_EMBED_BYTES: u64 = 16 * 1024 * 1024;

/// Code blocks with more lines may break across printed pages.
const MAX_WHOLE_CODE_LINES: usize = 30;

/// Longer words in a table on paper may break.
const MAX_WHOLE_WORD: usize = 28;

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
    /// The rmdv look to copy. `None` follows the reader's system light/dark
    /// setting with rmdv's default themes, in `auto_look`'s reading settings.
    pub style: Option<ExportStyle>,
    /// Reading settings for a page that follows the system theme.
    pub auto_look: AutoLook,
    /// Lay the page out for paper (see [`crate::print::paper_html`]).
    pub paper: Option<Paper>,
}

/// The reading settings a system-following (`auto`) export keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoLook {
    pub font_scale: f32,
    pub line_spacing: crate::theme::LineSpacing,
    pub reading_width: ReadingWidth,
    pub soft_syntax: bool,
    /// The themes for a light and a dark system.
    pub light: Palette,
    pub dark: Palette,
}

impl Default for AutoLook {
    fn default() -> Self {
        AutoLook {
            font_scale: 1.0,
            line_spacing: crate::theme::LineSpacing::Default,
            reading_width: ReadingWidth::Default,
            soft_syntax: false,
            light: Palette::ONE_LIGHT,
            dark: Palette::ONE_DARK,
        }
    }
}

impl AutoLook {
    fn style(&self, palette: Palette) -> ExportStyle {
        let typography = Typography::DEFAULT
            .scaled(self.font_scale)
            .with_line_spacing(self.line_spacing);
        ExportStyle::new(
            palette.with_soft_syntax(self.soft_syntax),
            typography,
            self.reading_width,
        )
    }
}

/// The theme, type sizes and column width an export copies from rmdv.
#[derive(Debug, Clone, Copy)]
pub struct ExportStyle {
    pub palette: Palette,
    pub typography: Typography,
    /// The reading column's cap in CSS pixels (`INFINITY` = full width).
    pub max_width: f32,
}

impl ExportStyle {
    /// A style from a palette and rmdv's reading settings.
    pub fn new(
        palette: Palette,
        typography: Typography,
        reading_width: ReadingWidth,
    ) -> ExportStyle {
        ExportStyle {
            palette,
            typography,
            max_width: reading_width.max_width(typography.body_size),
        }
    }
}

/// How `rmdv export` picks its look: `auto` follows the reader's system,
/// any other value names a theme; `None` uses the theme saved in rmdv's
/// settings (or `auto` when none is saved). Either way the saved font size,
/// line spacing, reading width and soft syntax colors are kept. `Err` names
/// an unknown theme.
pub fn style_for_cli(theme: Option<&str>) -> Result<(Option<ExportStyle>, AutoLook), String> {
    let prefs = crate::prefs::load();
    crate::fonts::set_hanzi_shapes(prefs.hanzi_shapes);
    crate::fonts::set_picked_names(prefs.text_font.as_deref(), prefs.chinese_font.as_deref());
    let look = AutoLook {
        font_scale: crate::prefs::clamp_font_scale(prefs.font_scale),
        line_spacing: prefs.line_spacing,
        reading_width: prefs.reading_width,
        soft_syntax: prefs.soft_syntax,
        light: saved_palette(prefs.light_theme.as_deref()).unwrap_or(Palette::ONE_LIGHT),
        dark: saved_palette(prefs.dark_theme.as_deref()).unwrap_or(Palette::ONE_DARK),
    };
    let slug = match theme {
        Some(t) => t.to_string(),
        None => match prefs.theme.clone() {
            Some(t) => t,
            None => return Ok((None, look)),
        },
    };
    if slug.eq_ignore_ascii_case("auto") {
        return Ok((None, look));
    }
    let (palette, base) = if let Some(preset) = crate::theme::preset_by_slug(&slug) {
        (crate::theme::palette_for(preset), Typography::DEFAULT)
    } else {
        let mut errors = Vec::new();
        let custom = crate::theme_load::discover(&mut errors)
            .into_iter()
            .chain(crate::theme_load::bundled().iter().cloned())
            .find(|t| t.slug == slug);
        match custom {
            Some(t) => (t.palette, t.typography),
            None => {
                // A saved theme that no longer exists falls back to auto,
                // as the app does; a theme named on the command line is an
                // error.
                if theme.is_some() {
                    return Err(format!("unknown theme: {slug} (see `rmdv theme list`)"));
                }
                return Ok((None, look));
            }
        }
    };
    let typography = base
        .scaled(look.font_scale)
        .with_line_spacing(look.line_spacing);
    Ok((
        Some(ExportStyle::new(
            palette.with_soft_syntax(look.soft_syntax),
            typography,
            look.reading_width,
        )),
        look,
    ))
}

/// The palette of a theme saved in the settings, if it still exists.
fn saved_palette(slug: Option<&str>) -> Option<Palette> {
    let slug = slug?;
    if let Some(preset) = crate::theme::preset_by_slug(slug) {
        return Some(crate::theme::palette_for(preset));
    }
    crate::theme_load::discover(&mut Vec::new())
        .into_iter()
        .chain(crate::theme_load::bundled().iter().cloned())
        .find(|t| t.slug == slug)
        .map(|t| t.palette)
}

/// The themes the app switches between with the system.
fn auto_styles(look: &AutoLook) -> (ExportStyle, ExportStyle) {
    (look.style(look.light), look.style(look.dark))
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
        in_table: false,
    };
    for b in &blocks {
        w.block(b);
    }
    let mut page = String::with_capacity(w.out.len() + 8192);
    page.push_str("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    page.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let scheme = match &opts.style {
        Some(st) if st.palette.is_dark() => "dark",
        Some(_) => "light",
        None => "light dark",
    };
    let _ = writeln!(page, "<meta name=\"color-scheme\" content=\"{scheme}\">");
    page.push_str(concat!(
        "<meta name=\"generator\" content=\"rmdv ",
        env!("CARGO_PKG_VERSION"),
        "\">\n"
    ));
    if let Some(paper) = &opts.paper {
        let remote = if opts.offline { "" } else { " http: https:" };
        let script = match paper {
            Paper::Dialog { nonce } => format!("; script-src 'nonce-{nonce}'"),
            Paper::Pdf(_) => String::new(),
        };
        let _ = writeln!(page, "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:{remote}; style-src 'unsafe-inline'{script}\">");
    } else if opts.offline {
        // Belt and braces: even an `<img>` written by hand in the Markdown
        // cannot reach the network.
        page.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n");
    }
    let _ = writeln!(page, "<title>{}</title>", esc(&title));
    page.push_str("<style>\n");
    page.push_str(&stylesheet(opts.style.as_ref(), &opts.auto_look));
    if let Some(paper) = &opts.paper {
        page.push_str(PAPER_CSS);
        page.push_str(match paper {
            Paper::Pdf(PaperSize::A4) => "@page{size:A4}\n",
            Paper::Pdf(PaperSize::Letter) => "@page{size:letter}\n",
            Paper::Dialog { .. } => "",
        });
        if matches!(paper, Paper::Pdf(_)) {
            page.push_str(PAGE_NUMBER_CSS);
        }
    }
    page.push_str("</style>\n</head>\n<body>\n<main class=\"rmdv\">\n");
    page.push_str(&w.out);
    page.push_str("</main>\n");
    if let Some(Paper::Dialog { nonce }) = &opts.paper {
        // Once every picture is there.
        let _ = writeln!(page, "<script nonce=\"{nonce}\">addEventListener('load',()=>setTimeout(()=>print(),100))</script>");
    }
    page.push_str("</body>\n</html>\n");
    page
}

/// The app's "Export as HTML": write `src` (the open document at `path`)
/// in `style` to [`app_export_target`] and return where it went.
pub fn export_document(
    path: &Path,
    src: &str,
    style: ExportStyle,
    offline: bool,
) -> Result<PathBuf, String> {
    let out = app_export_target(path);
    let html = to_html(
        src,
        &ExportOptions {
            base_dir: path.parent().map(Path::to_path_buf),
            title: None,
            fallback_title: path
                .file_stem()
                .map(|s| crate::compat::display_file_name(&s.to_string_lossy()).into_owned()),
            offline,
            style: Some(style),
            auto_look: AutoLook::default(),
            paper: None,
        },
    );
    std::fs::write(&out, html).map_err(|e| format!("couldn't write {}: {e}", out.display()))?;
    Ok(out)
}

/// Where the app's "Export as HTML" writes: `notes.html` beside the
/// document, unless that name holds a file rmdv did not export, in which case
/// `notes (2).html`, `notes (3).html`, … The first free name or earlier rmdv
/// export wins.
pub fn app_export_target(input: &Path) -> PathBuf {
    free_target(input, "html", is_rmdv_export)
}

/// `input` with the extension `ext`, or its first numbered name that is free
/// or holds a file for which `ours` says yes.
pub(crate) fn free_target(input: &Path, ext: &str, ours: fn(&Path) -> bool) -> PathBuf {
    let first = input.with_extension(ext);
    if !first.exists() || ours(&first) {
        return first;
    }
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export".to_string());
    let dir = input.parent().unwrap_or(Path::new("."));
    for n in 2..1000 {
        let p = dir.join(format!("{stem} ({n}).{ext}"));
        if !p.exists() || ours(&p) {
            return p;
        }
    }
    dir.join(format!("{stem} (rmdv).{ext}"))
}

/// Whether `path` is a page rmdv exported (its generator tag says so).
pub fn is_rmdv_export(path: &Path) -> bool {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = Vec::with_capacity(1024);
    if f.take(1024).read_to_end(&mut head).is_err() {
        return false;
    }
    is_rmdv_page(&head)
}

/// [`is_rmdv_export`] of a page already read.
pub fn is_rmdv_page(page: &[u8]) -> bool {
    let head = &page[..page.len().min(1024)];
    String::from_utf8_lossy(head).contains("<meta name=\"generator\" content=\"rmdv ")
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
            Inline::Text(t)
            | Inline::Code(t)
            | Inline::Math { text: t, .. }
            | Inline::Image { alt: t, .. } => s.push_str(t),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => s.push_str(&plain(c)),
            Inline::Link { children, .. } => s.push_str(&plain(children)),
        }
    }
    s
}

struct Writer<'a> {
    out: String,
    opts: &'a ExportOptions,
    in_table: bool,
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
            Block::List {
                ordered,
                start,
                items,
            } => self.list(*ordered, *start, items),
            Block::Table {
                aligns,
                headers,
                rows,
            } => {
                let align = |column: usize| match aligns.get(column) {
                    Some(Align::Left) => " style=\"text-align:left\"",
                    Some(Align::Center) => " style=\"text-align:center\"",
                    Some(Align::Right) => " style=\"text-align:right\"",
                    _ => "",
                };
                self.in_table = true;
                // A sheet does not scroll sideways, so many columns get
                // smaller type.
                let columns = rows.iter().map(Vec::len).chain([headers.len()]).max();
                self.out.push_str(match columns {
                    Some(9..) if self.opts.paper.is_some() => {
                        "<div class=\"table widest\"><table>\n"
                    }
                    Some(6..) if self.opts.paper.is_some() => "<div class=\"table wide\"><table>\n",
                    _ => "<div class=\"table\"><table>\n",
                });
                if headers.iter().any(|h| !h.is_empty()) {
                    self.out.push_str("<thead><tr>");
                    for (column, h) in headers.iter().enumerate() {
                        let _ = write!(self.out, "<th{}>", align(column));
                        self.inlines(h);
                        self.out.push_str("</th>");
                    }
                    self.out.push_str("</tr></thead>\n");
                }
                self.out.push_str("<tbody>\n");
                for row in rows {
                    self.out.push_str("<tr>");
                    for (column, cell) in row.iter().enumerate() {
                        let _ = write!(self.out, "<td{}>", align(column));
                        self.inlines(cell);
                        self.out.push_str("</td>");
                    }
                    self.out.push_str("</tr>\n");
                }
                self.out.push_str("</tbody></table></div>\n");
                self.in_table = false;
            }
            Block::Image {
                url,
                alt,
                link,
                width,
            } => {
                self.out.push_str("<p class=\"image\">");
                if let Some(link) = link.as_ref().filter(|l| self.links_to(l)) {
                    let _ = write!(self.out, "<a href=\"{}\">", esc(&self.href(link)));
                }
                self.image(url, alt, *width);
                if link.as_ref().is_some_and(|l| self.links_to(l)) {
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

    fn list(&mut self, ordered: bool, start: u64, items: &[ListItem]) {
        let tag = if ordered { "ol" } else { "ul" };
        let tasks = items.iter().any(|i| i.task.is_some());
        let _ = write!(self.out, "<{tag}");
        if ordered && start != 1 {
            let _ = write!(self.out, " start=\"{start}\"");
        }
        if tasks {
            self.out.push_str(" class=\"tasks\"");
        }
        self.out.push_str(">\n");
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
            // Nothing on paper can be clicked open.
            let open = if fold == Some(true) && self.opts.paper.is_none() {
                ""
            } else {
                " open"
            };
            let _ = write!(
                self.out,
                "<details class=\"callout callout-{class}\" style=\"--c:{}\"{open}><summary class=\"callout-title\">",
                callout_css_color(kind)
            );
            self.inlines(&heading);
            self.out
                .push_str("</summary>\n<div class=\"callout-body\">\n");
            for b in blocks {
                self.block(b);
            }
            self.out.push_str("</div></details>\n");
        } else {
            let _ = write!(
                self.out,
                "<div class=\"callout callout-{class}\" style=\"--c:{}\">",
                callout_css_color(kind)
            );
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
        // A long block may run over the end of a page; a short one moves to
        // the next.
        self.out
            .push_str(if code.lines().count() > MAX_WHOLE_CODE_LINES {
                "<pre class=\"long\">"
            } else {
                "<pre>"
            });
        match lang {
            Some(l) if !l.is_empty() => {
                let _ = write!(self.out, "<code class=\"language-{}\">", esc(l));
            }
            _ => self.out.push_str("<code>"),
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
        let palette = match &self.opts.style {
            Some(st) => st.palette,
            None => auto_styles(&self.opts.auto_look).0.palette,
        };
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
                    self.text(line);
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
                self.out.push_str("<code>");
                self.text(c);
                self.out.push_str("</code>");
            }
            Inline::Emph(c) => self.wrap("em", c),
            Inline::Strong(c) => self.wrap("strong", c),
            Inline::Strike(c) => self.wrap("del", c),
            Inline::Highlight(c) => self.wrap("mark", c),
            Inline::Tag { tag, children } => self.wrap(
                match tag {
                    InlineTag::Underline => "u",
                    InlineTag::Sub => "sub",
                    InlineTag::Sup => "sup",
                    InlineTag::Kbd => "kbd",
                },
                children,
            ),
            Inline::Image {
                url,
                alt,
                link,
                width,
            } => {
                if let Some(link) = link.as_ref().filter(|l| self.links_to(l)) {
                    let _ = write!(self.out, "<a href=\"{}\">", esc(&self.href(link)));
                }
                self.image(url, alt, *width);
                if link.as_ref().is_some_and(|l| self.links_to(l)) {
                    self.out.push_str("</a>");
                }
            }
            // A PDF has no folder its links to other files start from.
            Inline::Link { url, children } if !self.links_to(url) => self.inlines(children),
            Inline::Link { url, children } => {
                let href = self.href(url);
                let _ = write!(self.out, "<a href=\"{}\">", esc(&href));
                self.inlines(children);
                self.out.push_str("</a>");
            }
        }
    }

    /// Whether a link to `url` is one: on paper, only to the web, to an
    /// address or within the page.
    fn links_to(&self, url: &str) -> bool {
        self.opts.paper.is_none()
            || is_remote(url)
            || url.starts_with("mailto:")
            || self.href(url).starts_with('#')
    }

    /// Escaped text. A table on paper must fit the sheet, so its very long
    /// words get places to break.
    fn text(&mut self, text: &str) {
        if !self.in_table || self.opts.paper.is_none() {
            self.out.push_str(&esc(text));
            return;
        }
        for piece in text.split_inclusive(char::is_whitespace) {
            let letters: Vec<char> = piece.chars().collect();
            if letters.len() <= MAX_WHOLE_WORD {
                self.out.push_str(&esc(piece));
                continue;
            }
            for (n, part) in letters.chunks(MAX_WHOLE_WORD / 2).enumerate() {
                if n > 0 {
                    self.out.push_str("<wbr>");
                }
                self.out.push_str(&esc(&part.iter().collect::<String>()));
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

    fn image(&mut self, url: &str, alt: &str, width: Option<u32>) {
        let size = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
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
                    "<img src=\"{}\" alt=\"{}\"{size}{}>",
                    esc(url),
                    esc(alt),
                    // Paper needs every picture before it is printed.
                    if self.opts.paper.is_some() {
                        ""
                    } else {
                        " loading=\"lazy\""
                    }
                );
            }
            return;
        }
        if url.starts_with("data:") {
            let _ = write!(
                self.out,
                "<img src=\"{}\" alt=\"{}\"{size}>",
                esc(url),
                esc(alt)
            );
            return;
        }
        match self.embed_local(url) {
            Some(data) => {
                let _ = write!(self.out, "<img src=\"{data}\" alt=\"{}\"{size}>", esc(alt));
            }
            // Nothing for the browser to find: the page has no folder.
            None if self.opts.paper.is_some() => {
                let label = if alt.is_empty() { url } else { alt };
                let _ = write!(
                    self.out,
                    "<span class=\"image-offline\">[image: {}]</span>",
                    esc(label)
                );
            }
            None => {
                let src = self.href(url);
                let _ = write!(
                    self.out,
                    "<img src=\"{}\" alt=\"{}\"{size}>",
                    esc(&src),
                    esc(alt)
                );
            }
        }
    }

    fn embed_local(&self, url: &str) -> Option<String> {
        let path = local_image_path(url, self.opts.base_dir.as_deref())?;
        let mime = image_mime(&path)?;
        let meta = std::fs::metadata(&path).ok()?;
        // Paper cannot link to the file instead.
        let max = match self.opts.paper {
            Some(_) => MAX_EMBED_BYTES * 4,
            None => MAX_EMBED_BYTES,
        };
        if !meta.is_file() || meta.len() > max {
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

/// A callout's hue. One mid tone serves light and dark pages; the reader
/// (`render::callout_color`) picks a tone for each.
fn callout_css_color(kind: &str) -> &'static str {
    match kind {
        "tip" | "hint" | "important" | "success" | "check" | "done" => "#2ea043",
        "warning" | "caution" | "attention" | "question" | "help" | "faq" => "#d9821a",
        "danger" | "error" | "failure" | "fail" | "missing" | "bug" => "#d73a49",
        "example" => "#8957e5",
        "quote" | "cite" | "aside" | "details" => "var(--muted)",
        _ => "#3b82d6",
    }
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
        "--bg:{};--fg:{};--muted:{};--accent:{};--code-bg:{};--code-border:{};--rule:{};--mark:{};--chip:{};\
         --kw:{};--ty:{};--fn:{};--str:{};--num:{};--com:{};--op:{};--const:{};--var:{};--punct:{};",
        css_color(p.bg),
        css_color(p.fg),
        css_color(p.muted),
        css_color(p.accent),
        css_color(p.code_bg),
        css_color(p.code_border),
        css_color(p.rule),
        css_color(crate::render::mark_color(p)),
        css_color(p.chip()),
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

fn type_vars(st: &ExportStyle) -> String {
    let t = &st.typography;
    let max = if st.max_width.is_finite() {
        format!("{:.0}px", st.max_width)
    } else {
        "none".to_string()
    };
    format!(
        "--body:{:.2}px;--lh:{:.3};--h1:{:.2}px;--h2:{:.2}px;--h3:{:.2}px;--h4:{:.2}px;--h5:{:.2}px;--h6:{:.2}px;--code:{:.2}px;--maxw:{max};",
        t.body_size,
        t.line_height,
        t.h1_size,
        t.h2_size,
        t.h3_size,
        t.h4_size,
        t.h5_size,
        t.h6_size,
        t.code_size,
    )
}

fn stylesheet(style: Option<&ExportStyle>, look: &AutoLook) -> String {
    let root = match style {
        Some(st) => format!(":root{{{}{}}}\n", palette_vars(&st.palette), type_vars(st)),
        None => {
            let (light, dark) = auto_styles(look);
            format!(
                ":root{{{}{}}}\n@media (prefers-color-scheme: dark){{:root{{{}}}}}\n",
                palette_vars(&light.palette),
                type_vars(&light),
                palette_vars(&dark.palette),
            )
        }
    };
    // Diagrams are drawn in the light theme when the page follows the
    // system, so they keep a light card in dark mode.
    let diagram_bg = match style {
        Some(_) => "var(--bg)".to_string(),
        None => css_color(auto_styles(look).0.palette.bg),
    };
    let hanzi = if crate::fonts::simplified_shapes() {
        r#""Noto Sans SC","PingFang SC","Microsoft YaHei","Noto Sans TC""#
    } else {
        r#""Noto Sans TC","PingFang TC","Hiragino Sans","Noto Sans SC","Microsoft JhengHei""#
    };
    let [text, chinese] = crate::fonts::picked_names()
        .map(|name| name.as_deref().map(css_family).unwrap_or_default());
    let base = BASE_CSS
        .replace("HANZI_FACES", hanzi)
        .replace("TEXT_FONT", &text)
        .replace("CHINESE_FONT", &chinese);
    format!("{root}figure.diagram{{background:{diagram_bg}}}\n{base}")
}

/// A picked family as an entry of a CSS font list, with its comma. The name
/// comes from a font file, so nothing in it may end the string or the style
/// element.
fn css_family(name: &str) -> String {
    let special = |c: char| c.is_control() || matches!(c, '"' | '\\' | '<' | '>');
    let name: String = name.chars().filter(|c| !special(*c)).collect();
    format!("\"{name}\",")
}

const BASE_CSS: &str = r#"*{box-sizing:border-box}
html{background:var(--bg);color:var(--fg)}
body{margin:0;font-size:var(--body);line-height:var(--lh);font-family:TEXT_FONTInter,CHINESE_FONT-apple-system,BlinkMacSystemFont,"Segoe UI",HANZI_FACES,Helvetica,Arial,sans-serif;-webkit-text-size-adjust:100%;-webkit-font-smoothing:antialiased}
.rmdv{max-width:calc(var(--maxw) + 4rem);margin:0 auto;padding:3rem 2rem 5rem;overflow-wrap:break-word}
h1,h2,h3,h4,h5,h6{line-height:1.3;margin:1em 0 .45em;font-weight:600}
h1{font-size:var(--h1);margin-top:1.08em}h2{font-size:var(--h2);margin-top:1.1em}h3{font-size:var(--h3)}
h4{font-size:var(--h4)}h5{font-size:var(--h5)}h6{font-size:var(--h6);color:var(--muted)}
.rmdv>:first-child{margin-top:0}
p,ul,ol,blockquote,pre,.table,figure,.callout,.math{margin:0 0 .9em}
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}
ul,ol{padding-left:1.6em}li{margin:.15em 0}li>ul,li>ol{margin:.15em 0}
ul.tasks{list-style:none;padding-left:.4em}li.task>input{margin:0 .45em 0 0;vertical-align:-.1em;accent-color:var(--accent)}
blockquote{padding:0 1em;color:var(--muted);border-left:3px solid var(--rule)}
code{font-family:"JetBrains Mono",ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:var(--code);background:var(--chip);border-radius:3px;padding:.05em .3em}
pre{background:var(--code-bg);border:1px solid var(--code-border);border-radius:8px;padding:10px 12px;overflow:auto;line-height:1.5}
pre code{background:none;border:0;padding:0}
hr{border:0;border-top:1px solid var(--rule);margin:1.6em 0}
kbd{font:.85em/1.2 "JetBrains Mono",ui-monospace,Menlo,monospace;border:1px solid var(--code-border);border-bottom-width:2px;border-radius:4px;padding:.1em .4em;background:var(--code-bg)}
mark{background:var(--mark);color:inherit;border-radius:3px;padding:0 .15em}
del{color:var(--muted)}
img{max-width:100%;height:auto;border-radius:6px}
.table{overflow-x:auto}
table{border-collapse:collapse;width:100%}
th,td{border:1px solid var(--rule);padding:.4em .8em;text-align:left;vertical-align:top}
th{background:var(--code-bg);font-weight:600}
figure.diagram{margin:0 0 .9em;padding:1em;border:1px solid var(--code-border);border-radius:8px;overflow:auto;text-align:center}
figure.diagram svg{max-width:100%;height:auto}
.math{overflow-x:auto;text-align:center}.math svg{max-width:100%;height:auto}
.imath{font-family:"Latin Modern Math","STIX Two Math","Cambria Math",math,serif;font-size:1.1em;white-space:nowrap}
.callout{--c:var(--accent);border:1px solid color-mix(in srgb,var(--c) 35%,transparent);border-radius:8px;padding:10px 14px;background:color-mix(in srgb,var(--c) 8%,transparent)}
.callout-title{font-weight:700;color:var(--fg);margin-bottom:.3em}
summary.callout-title{cursor:pointer}summary.callout-title::marker{color:var(--c)}
.callout-body>:last-child{margin-bottom:0}
.footnote{font-size:.9em;color:var(--muted);display:flex;gap:.6em;border-top:1px solid var(--rule);padding-top:.5em;margin-top:1.5em}
.footnote+.footnote{border-top:0;margin-top:0}
.footnote-label{font-weight:600}.footnote>p{margin:0}
.image-offline{color:var(--muted)}
.hl-kw{color:var(--kw)}.hl-ty{color:var(--ty)}.hl-fn{color:var(--fn)}.hl-str{color:var(--str)}.hl-num{color:var(--num)}
.hl-com{color:var(--com);font-style:italic}.hl-op{color:var(--op)}.hl-const{color:var(--const)}.hl-var{color:var(--var)}.hl-punct{color:var(--punct)}
::selection{background:var(--mark)}
@media print{.rmdv{max-width:none;padding:0}pre,figure,.callout{break-inside:avoid}
pre.long{break-inside:auto;box-decoration-break:clone;-webkit-box-decoration-break:clone}
pre,figure.diagram,.table,.math{overflow:visible}pre code{white-space:pre-wrap;overflow-wrap:anywhere}
h1,h2,h3,h4,h5,h6,.callout-title{break-after:avoid}tr,img,.math{break-inside:avoid}p,li{orphans:2;widows:2}}
"#;

/// Added for a page made for paper.
const PAPER_CSS: &str = r#"@page{margin:18mm 16mm}
html{-webkit-print-color-adjust:exact;print-color-adjust:exact}
summary.callout-title{list-style:none}summary.callout-title::marker{content:""}
.wide{font-size:.85em}.widest{font-size:.68em}.wide th,.wide td,.widest th,.widest td{padding:.3em .45em}
img{max-height:240mm;object-fit:contain}figure.diagram svg{max-height:225mm}
"#;

const PAGE_NUMBER_CSS: &str = "@page{@bottom-center{content:counter(page) \" / \" counter(pages);font:9pt Inter,-apple-system,\"Segoe UI\",sans-serif;color:#777}}\n";

#[cfg(test)]
mod tests {
    use super::*;

    fn export(src: &str) -> String {
        to_html(src, &ExportOptions::default())
    }

    #[test]
    fn auto_uses_the_themes_picked_for_light_and_dark() {
        let look = AutoLook {
            light: saved_palette(Some("macos-light")).expect("a preset"),
            dark: saved_palette(Some("macos-dark")).expect("a preset"),
            ..AutoLook::default()
        };
        let css = stylesheet(None, &look);
        for pal in [Palette::MAC_LIGHT, Palette::MAC_DARK] {
            let sheet = format!("--bg:{}", css_color(pal.bg));
            assert!(css.contains(&sheet), "{sheet} missing from {css}");
        }
        assert!(saved_palette(Some("no-such-theme")).is_none());
    }

    #[test]
    fn picked_fonts_come_before_the_ones_they_replace() {
        let fonts = || {
            let css = stylesheet(None, &AutoLook::default());
            let at = css.find("font-family:").expect("a font list");
            css[at..].chars().take(70).collect::<String>()
        };
        assert!(fonts().starts_with("font-family:Inter,-apple-system,"));
        crate::fonts::set_picked_names(Some("Georgia"), Some("Kaiti</style>\" TC"));
        let list = r#"font-family:"Georgia",Inter,"Kaiti/style TC",-apple-system,"#;
        assert!(fonts().starts_with(list), "{}", fonts());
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
    fn alignment_sizes_numbers_and_tags_are_kept() {
        let html = export(
            "| a | b |\n|:-:|--:|\n| ![x](http://x.y/i.png) | H<sub>2</sub> |\n\n\
             3. c\n\n![w\\|40](http://x.y/w.png)\n",
        );
        for want in [
            "<th style=\"text-align:center\">a</th>",
            "<td style=\"text-align:right\">H<sub>2</sub></td>",
            "<td style=\"text-align:center\"><img src=\"http://x.y/i.png\"",
            "<ol start=\"3\">",
            "alt=\"w\" width=\"40\"",
        ] {
            assert!(html.contains(want), "{want}\n{html}");
        }
        let html = export("<table><tr><td>a</td></tr></table>\n");
        assert!(!html.contains("<thead>") && html.contains("<td>a</td>"));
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
    fn a_theme_style_pins_its_colors_and_sizes() {
        let t = Typography::DEFAULT.scaled(1.25);
        let html = to_html(
            "# T\n",
            &ExportOptions {
                style: Some(ExportStyle::new(Palette::DRACULA, t, ReadingWidth::Wide)),
                ..Default::default()
            },
        );
        assert!(html.contains("content=\"dark\""));
        assert!(!html.contains("prefers-color-scheme"));
        assert!(html.contains(&format!("--bg:{}", css_color(Palette::DRACULA.bg))));
        assert!(html.contains("--body:20.00px"));
        let auto = export("# T\n");
        assert!(auto.contains("prefers-color-scheme: dark"));
        let scaled = to_html(
            "# T\n",
            &ExportOptions {
                auto_look: AutoLook {
                    font_scale: 1.25,
                    ..AutoLook::default()
                },
                ..Default::default()
            },
        );
        assert!(scaled.contains("prefers-color-scheme: dark"));
        assert!(
            scaled.contains("--body:20.00px"),
            "auto keeps the font size"
        );
        assert!(auto.contains(&format!("--bg:{}", css_color(Palette::ONE_LIGHT.bg))));
    }

    #[test]
    fn app_export_never_overwrites_a_foreign_html_file() {
        let dir = std::env::temp_dir().join(format!("rmdv-export-target-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let md = dir.join("note.md");
        std::fs::write(&md, "# n\n").unwrap();
        assert_eq!(app_export_target(&md), dir.join("note.html"));
        std::fs::write(
            dir.join("note.html"),
            to_html("# n\n", &ExportOptions::default()),
        )
        .unwrap();
        assert_eq!(
            app_export_target(&md),
            dir.join("note.html"),
            "an earlier export is replaced"
        );
        std::fs::write(dir.join("note.html"), "<html>mine</html>").unwrap();
        assert_eq!(app_export_target(&md), dir.join("note (2).html"));
        let style = ExportStyle::new(Palette::NORD, Typography::DEFAULT, ReadingWidth::Default);
        let out = export_document(&md, "# Exported\n", style, false).unwrap();
        assert_eq!(out, dir.join("note (2).html"));
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.contains("<title>Exported</title>"));
        assert_eq!(
            std::fs::read_to_string(dir.join("note.html")).unwrap(),
            "<html>mine</html>"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn footnotes_link_to_their_definition() {
        let html = export("Text[^1].\n\n[^1]: The note.\n");
        assert!(html.contains("href=\"#^1\""));
        assert!(html.contains("id=\"^1\""));
    }
}
