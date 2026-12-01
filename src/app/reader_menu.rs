//! The reader's context menu (MDV-048 P6). A right press in the reader
//! reports, in order: the press itself ([`Message::PointerRightPress`]), the
//! element under it when it has its own items ([`Message::ReaderTarget`]),
//! then what the reader's text holds there ([`Message::ReaderContextMenu`]):
//! the link under the pointer and the selected text. The press changes no
//! selection.

use super::*;

impl App {
    /// Keep the innermost reader element of the current right press.
    pub(super) fn note_reader_target(&mut self, target: ReaderTarget) {
        self.reader_menu_target.get_or_insert(target);
    }

    /// Open the reader's menu for `hit` and the element noted for the same
    /// press.
    pub(super) fn open_reader_context_menu(&mut self, hit: ReaderHit) -> Task<Message> {
        let target = self.reader_menu_target.take();
        if self.file.is_none() || self.overlay != Overlay::None {
            return Task::none();
        }
        let entries = self.reader_menu_entries(&hit, target.as_ref());
        self.open_context_menu(entries, None);
        Task::none()
    }

    fn reader_menu_entries(
        &self,
        hit: &ReaderHit,
        target: Option<&ReaderTarget>,
    ) -> Vec<MenuEntry> {
        let whole_document = self.reader_select_all && self.reader_shows_document();
        let copy = if whole_document {
            Some(Message::CopyDocument)
        } else {
            hit.selection.clone().map(Message::CopyCode)
        };
        let select_all = (self.reader_shows_document() && !self.ast.is_empty())
            .then_some(Message::SelectAllDocument);
        let selection = vec![
            menu_item("Copy", copy).shortcut(Some("⌘C")),
            menu_item("Select All", select_all).shortcut(Some("⌘A")),
        ];

        // The link and the element under the pointer.
        let link = hit.link.as_deref().or(match target {
            Some(ReaderTarget::Image { link, .. }) => link.as_deref(),
            _ => None,
        });
        let here = link.map_or_else(Vec::new, |link| {
            vec![
                MenuEntry::item("Open Link", Message::OpenLink(link.to_owned())),
                MenuEntry::item("Copy Link Address", Message::CopyCode(link.to_owned())),
            ]
        });
        let copy_item =
            |label, text: &String| MenuEntry::item(label, Message::CopyCode(text.clone()));
        let element = match target {
            Some(ReaderTarget::Image { key, .. }) => {
                let open = self.image_viewable(key);
                vec![
                    menu_item(
                        "Open Image",
                        open.then(|| Message::OpenImageZoom(key.clone())),
                    ),
                    // Iced's clipboard holds text only: the address, not the
                    // picture.
                    copy_item("Copy Image Address", key),
                ]
            }
            Some(ReaderTarget::Code(code)) => vec![copy_item("Copy Code", code)],
            Some(ReaderTarget::Heading(id)) => vec![menu_item(
                "Copy Link to Heading",
                self.heading_link(*id).map(Message::CopyCode),
            )],
            Some(ReaderTarget::Diagram(hash)) => vec![MenuEntry::item(
                "Copy Source",
                Message::CopyDiagramSource(*hash),
            )],
            Some(ReaderTarget::Math(source)) => vec![copy_item("Copy Source", source)],
            None => Vec::new(),
        };
        let blank = here.is_empty() && element.is_empty();
        // A press inside the selection is about the selection first.
        let mut sections = if hit.in_selection || whole_document {
            vec![selection, here, element]
        } else {
            vec![here, element, selection]
        };
        if blank {
            sections.push(self.reader_document_entries());
            sections.push(self.reader_view_entries());
        }
        menu_sections(sections)
    }

    /// Copy Path and Reveal in Finder for the open file. Their shortcuts
    /// show only while the shortcuts act on the same file.
    fn reader_document_entries(&self) -> Vec<MenuEntry> {
        let Some(file) = self.file.clone() else {
            return Vec::new();
        };
        let same = self.focused_file_path().as_ref() == Some(&file);
        vec![
            copy_path_item("Copy Path", Some(&file)).shortcut(same.then_some("⌘⌥C")),
            MenuEntry::item("Reveal in Finder", Message::RevealPath(file))
                .shortcut(same.then_some("⌘⌥R")),
        ]
    }

    /// The view switch: the current view is shown, greyed out.
    fn reader_view_entries(&self) -> Vec<MenuEntry> {
        [
            (ToolbarView::Read, ViewMode::Rendered, "Read", None),
            (ToolbarView::Edit, ViewMode::Raw, "Edit", Some("⌘E")),
            (
                ToolbarView::Mindmap,
                ViewMode::Mindmap,
                "Mind Map",
                Some("⌘M"),
            ),
        ]
        .into_iter()
        .map(|(view, mode, label, shortcut)| {
            if self.view_mode == mode {
                MenuEntry::disabled(label)
            } else {
                MenuEntry::item(label, Message::ToolbarView(view)).shortcut(shortcut)
            }
        })
        .collect()
    }

    /// The text of heading `id`.
    pub(super) fn heading_text(&self, id: crate::ast::BlockId) -> Option<String> {
        self.ast.iter().find_map(|(block_id, block)| match block {
            Block::Heading { inlines, .. } if *block_id == id => {
                Some(crate::ipc::sections::inline_text(inlines))
            }
            _ => None,
        })
    }

    /// `<path>#<slug>` for heading `id`: the path from the workspace root
    /// (or the file name outside a workspace), and the slug the link
    /// resolver matches.
    pub(super) fn heading_link(&self, id: crate::ast::BlockId) -> Option<String> {
        self.heading_link_for(&self.heading_text(id)?)
    }

    /// `<path>#<slug>` for a heading of the open document titled `title`.
    pub(super) fn heading_link_for(&self, title: &str) -> Option<String> {
        let slug = slugify(title);
        let file = self.file.as_deref()?;
        let relative = self
            .workspace
            .as_deref()
            .and_then(|root| file.strip_prefix(root).ok())
            .filter(|rel| !rel.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(file.file_name().unwrap_or_default()));
        let path = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        Some(format!("{path}#{slug}"))
    }

    /// Whether the viewer can show the image cached under `key`: not one
    /// that failed or is still loading.
    fn image_viewable(&self, key: &str) -> bool {
        match self.image_cache.get(key) {
            Some(ImageState::Failed | ImageState::Loading) => false,
            Some(_) => true,
            // A local image the renderer loads itself; a remote one that
            // has not arrived yet shows a placeholder.
            None => !is_remote_url(key),
        }
    }
}
