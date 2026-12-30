//! Link hover previews: resting on a link to a Markdown file or a heading
//! shows the heading and the first lines under it above the link pill.
//!
//! The file read and the excerpt run off the update thread, after a short
//! delay so a pointer passing over links does not read files. Each hover
//! takes a new token; a late result for an older hover is dropped.

use super::*;
use crate::link_preview::LinkPreview;

/// How long the pointer rests on a link before its preview loads.
pub(super) const LINK_PREVIEW_DELAY: std::time::Duration = std::time::Duration::from_millis(350);

/// Where a preview's text comes from.
#[derive(Debug, Clone)]
pub(super) enum PreviewSource {
    /// A `#heading` in the open document: its text is already in memory.
    Open {
        source: String,
        fragment: String,
        is_tex: bool,
    },
    /// Another Markdown file, read from disk, from a heading or the top.
    File {
        path: PathBuf,
        fragment: Option<String>,
    },
}

/// The preview source of a hovered `url`, if it gets a preview: a heading
/// in the open document, or a local Markdown file that exists.
pub(super) fn preview_source(
    url: &str,
    current_file: Option<&std::path::Path>,
    current_source: &str,
) -> Option<PreviewSource> {
    let (target, fragment) = match url.split_once('#') {
        Some((t, f)) => (t, Some(f.to_string()).filter(|f| !f.is_empty())),
        None => (url, None),
    };
    let open = |fragment: String| PreviewSource::Open {
        source: current_source.to_string(),
        fragment,
        is_tex: is_tex_path(current_file),
    };
    if target.is_empty() {
        // The card reads Markdown; a page's headings are HTML.
        return fragment.filter(|_| !is_html_path(current_file)).map(open);
    }
    if is_external_link(target) {
        return None;
    }
    let path = resolve_image_path(target, current_file)?;
    if !has_preview(&path) || !path.is_file() {
        return None;
    }
    let same_file = current_file.is_some_and(|current| {
        canonicalize_existing_path(current.to_path_buf())
            == canonicalize_existing_path(path.clone())
    });
    match fragment {
        Some(fragment) if same_file => Some(open(fragment)),
        fragment => Some(PreviewSource::File { path, fragment }),
    }
}

/// Files whose text the preview card can show as Markdown.
fn has_preview(path: &std::path::Path) -> bool {
    use crate::prepare::Kind;
    link_opens_in_app(path)
        && matches!(
            document_kind(Some(path)),
            Kind::Markdown | Kind::Tex | Kind::Data(_)
        )
}

/// Builds a preview; `None` when the file cannot be read or the heading is
/// not there. Blocking: run it off the update thread.
pub(super) fn build_preview(source: PreviewSource) -> Option<LinkPreview> {
    match source {
        PreviewSource::Open {
            source,
            fragment,
            is_tex,
        } => {
            let note = fragment
                .strip_prefix('^')
                .and_then(|label| Some((label, crate::parser::inline_footnote(&source, label)?)));
            if let Some((label, note)) = note {
                let title = format!("Footnote {label}");
                return Some(crate::link_preview::excerpt(&note, None, &title));
            }
            let line = line_for_fragment(&source, &fragment, is_tex)?;
            let title = fragment_title(&source, &fragment);
            Some(crate::link_preview::excerpt(&source, Some(line), &title))
        }
        PreviewSource::File { path, fragment } => {
            use std::io::Read;
            let file = std::fs::File::open(&path).ok()?;
            let mut bytes = Vec::new();
            file.take(crate::link_preview::MAX_READ_BYTES)
                .read_to_end(&mut bytes)
                .ok()?;
            let text = crate::encoding::decode_start(bytes).text;
            let is_tex = is_tex_path(Some(&path));
            let line = match fragment.as_deref() {
                Some(fragment) => Some(line_for_fragment(&text, fragment, is_tex)?),
                None => None,
            };
            let name = path
                .file_name()
                .map(|n| crate::compat::display_file_name(&n.to_string_lossy()).into_owned())
                .unwrap_or_default();
            Some(crate::link_preview::excerpt(&text, line, &name))
        }
    }
}

/// What a preview of `#fragment` is called when no heading leads it:
/// `Footnote 1` for `#^1` with a `[^1]:` definition, `Block` for another
/// `#^id`, the fragment itself otherwise.
fn fragment_title(source: &str, fragment: &str) -> String {
    match fragment.strip_prefix('^') {
        Some(label) if source.contains(&format!("[^{label}]:")) => format!("Footnote {label}"),
        Some(_) => "Block".to_string(),
        None => fragment.to_string(),
    }
}

impl App {
    /// A link was hovered: start the delay before its preview loads.
    pub(super) fn begin_link_preview(&mut self, url: &str) -> Task<Message> {
        self.link_preview_token = self.link_preview_token.wrapping_add(1);
        // A preview belongs to one hover: the same URL in another document
        // (or after an edit) can go somewhere else.
        self.link_preview = None;
        let target = url.split_once('#').map_or(url, |(t, _)| t);
        if !self.prefs.link_previews || is_external_link(target) {
            return Task::none();
        }
        let token = self.link_preview_token;
        Task::perform(
            async { tokio::time::sleep(LINK_PREVIEW_DELAY).await },
            move |_| Message::LinkPreviewDue(token),
        )
    }

    /// The delay passed: load the preview if the pointer is still there.
    pub(super) fn load_link_preview(&mut self, token: u64) -> Task<Message> {
        if token != self.link_preview_token {
            return Task::none();
        }
        let Some(url) = self.hovered_link.as_ref().map(|h| h.url.clone()) else {
            return Task::none();
        };
        let Some(source) = preview_source(&url, self.file.as_deref(), &self.source) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || build_preview(source))
                    .await
                    .ok()
                    .flatten()
            },
            move |preview| Message::LinkPreviewReady(token, url.clone(), preview),
        )
    }

    /// A preview finished loading; keep it only for the current hover.
    pub(super) fn finish_link_preview(
        &mut self,
        token: u64,
        url: String,
        preview: Option<LinkPreview>,
    ) {
        if token != self.link_preview_token
            || self.hovered_link.as_ref().is_none_or(|h| h.url != url)
        {
            return;
        }
        self.link_preview = preview.map(|p| (url, p));
        self.link_preview_at = self.link_preview.as_ref().and(reader_pointer());
    }

    /// The preview to show now: only for the link under the pointer.
    pub(super) fn shown_link_preview(&self) -> Option<&LinkPreview> {
        let hovered = self.hovered_link.as_ref()?;
        self.link_preview
            .as_ref()
            .filter(|(url, _)| *url == hovered.url)
            .map(|(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rmdv-link-hover-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        canonicalize_existing_path(dir)
    }

    #[test]
    fn previews_go_to_markdown_files_and_headings_only() {
        let d = dir("kinds");
        std::fs::write(d.join("a.md"), "# A\n").unwrap();
        std::fs::write(d.join("b.md"), "# B\n\nBody.\n").unwrap();
        std::fs::write(d.join("pic.png"), b"x").unwrap();
        let a = d.join("a.md");
        let src = "# A\n";
        assert!(matches!(
            preview_source("b.md", Some(&a), src),
            Some(PreviewSource::File { fragment: None, .. })
        ));
        assert!(matches!(
            preview_source("b.md#b", Some(&a), src),
            Some(PreviewSource::File {
                fragment: Some(_),
                ..
            })
        ));
        assert!(matches!(
            preview_source("#a", Some(&a), src),
            Some(PreviewSource::Open { .. })
        ));
        assert!(matches!(
            preview_source("a.md#a", Some(&a), src),
            Some(PreviewSource::Open { .. })
        ));
        assert!(preview_source("pic.png", Some(&a), src).is_none());
        assert!(preview_source("missing.md", Some(&a), src).is_none());
        assert!(preview_source("https://example.com/x.md", Some(&a), src).is_none());
        assert!(preview_source("#", Some(&a), src).is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_file_preview_reads_the_named_heading() {
        let d = dir("read");
        std::fs::write(
            d.join("b.md"),
            "# Bee\n\nTop.\n\n## Part two\n\nSecond part text.\n\n## Three\n\nNo.\n",
        )
        .unwrap();
        let p = build_preview(PreviewSource::File {
            path: d.join("b.md"),
            fragment: Some("part-two".into()),
        })
        .expect("preview");
        assert_eq!(p.title, "Part two");
        assert_eq!(p.body, "Second part text.");
        let missing = build_preview(PreviewSource::File {
            path: d.join("b.md"),
            fragment: Some("nope".into()),
        });
        assert!(missing.is_none(), "an unknown heading shows no preview");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_preview_shows_only_for_the_hover_it_was_loaded_for() {
        let preview = |t: &str| LinkPreview {
            title: t.into(),
            body: String::new(),
        };
        let mut app = App::default();
        let _ = app.update(Message::LinkHovered("a.md".into(), 1));
        let first = app.link_preview_token;
        let _ = app.update(Message::LinkHovered("b.md".into(), 2));
        // The first hover's preview arrives late: dropped.
        app.finish_link_preview(first, "a.md".into(), Some(preview("A")));
        assert!(app.shown_link_preview().is_none());
        let second = app.link_preview_token;
        app.finish_link_preview(second, "b.md".into(), Some(preview("B")));
        assert_eq!(
            app.shown_link_preview().map(|p| p.title.as_str()),
            Some("B")
        );
        // Hovering the same URL again (say, in another document) loads it
        // afresh instead of showing the old card.
        let _ = app.update(Message::LinkHovered("b.md".into(), 3));
        assert!(app.shown_link_preview().is_none());
        let third = app.link_preview_token;
        app.finish_link_preview(third, "b.md".into(), Some(preview("B2")));
        assert_eq!(
            app.shown_link_preview().map(|p| p.title.as_str()),
            Some("B2")
        );
        // Leaving the link hides it.
        let _ = app.update(Message::LinkLeft("b.md".into(), 3));
        assert!(app.shown_link_preview().is_none());
    }
}
