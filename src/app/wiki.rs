//! `[[wikilinks]]` and `![[embeds]]` (Obsidian, Bear, Logseq): the parser
//! leaves them as `wiki:` urls; here they become paths in the workspace
//! when a document is installed, so opening, hover previews, link pills
//! and image loading treat them like ordinary relative links.

use super::*;
use crate::compat::{resolve_wiki_target, WIKI_SCHEME};

/// Most directory entries one image lookup walks.
const IMAGE_WALK_MAX_ENTRIES: usize = 20_000;
/// Deepest folder one image lookup walks into.
const IMAGE_WALK_MAX_DEPTH: usize = 8;

impl App {
    /// Rewrite every `wiki:` url in `blocks` to the file it names, where
    /// one is found. Unfound targets keep their `wiki:` url; a click then
    /// reports the missing note.
    pub(super) fn resolve_wiki_urls(&mut self, blocks: &mut [(BlockId, Block)]) {
        if !blocks.iter().any(|(_, b)| block_has_wiki(b)) {
            return;
        }
        for (_, b) in blocks.iter_mut() {
            self.resolve_block(b);
        }
    }

    fn resolve_block(&mut self, b: &mut Block) {
        match b {
            Block::Heading { inlines, .. } | Block::Paragraph(inlines) => {
                self.resolve_inlines(inlines)
            }
            Block::Blockquote(blocks) => blocks.iter_mut().for_each(|b| self.resolve_block(b)),
            Block::Callout { title, blocks, .. } => {
                self.resolve_inlines(title);
                blocks.iter_mut().for_each(|b| self.resolve_block(b));
            }
            Block::List { items, .. } => items
                .iter_mut()
                .flat_map(|i| i.blocks.iter_mut())
                .for_each(|b| self.resolve_block(b)),
            Block::Table { headers, rows, .. } => {
                headers.iter_mut().for_each(|c| self.resolve_inlines(c));
                rows.iter_mut()
                    .flat_map(|r| r.iter_mut())
                    .for_each(|c| self.resolve_inlines(c));
            }
            Block::Image { url, .. } => self.resolve_image(url),
            _ => {}
        }
    }

    fn resolve_image(&mut self, url: &mut String) {
        if let Some(p) = url
            .strip_prefix(WIKI_SCHEME)
            .and_then(|target| self.find_wiki_image(target))
        {
            *url = p.to_string_lossy().into_owned();
        }
    }

    fn resolve_inlines(&mut self, inlines: &mut [Inline]) {
        for i in inlines {
            match i {
                Inline::Link { url, children } => {
                    if let Some(rest) = url.strip_prefix(WIKI_SCHEME) {
                        let (target, fragment) = match rest.split_once('#') {
                            Some((t, f)) => (t, Some(f)),
                            None => (rest, None),
                        };
                        let found = if target.is_empty() {
                            self.file.clone()
                        } else {
                            resolve_wiki_target(target, self.file.as_deref(), &self.workspace_files)
                        };
                        if let Some(p) = found {
                            let mut resolved = if target.is_empty() {
                                String::new()
                            } else {
                                p.to_string_lossy().into_owned()
                            };
                            if let Some(f) = fragment {
                                resolved.push('#');
                                resolved.push_str(f);
                            }
                            *url = resolved;
                        }
                    }
                    self.resolve_inlines(children);
                }
                Inline::Emph(c)
                | Inline::Strong(c)
                | Inline::Strike(c)
                | Inline::Highlight(c)
                | Inline::Tag { children: c, .. } => self.resolve_inlines(c),
                Inline::Image { url, .. } => self.resolve_image(url),
                Inline::Text(_) | Inline::Code(_) | Inline::Math { .. } => {}
            }
        }
    }

    /// An embedded image: beside the current file, at the workspace root,
    /// or the first file of that name found walking the workspace (bounded,
    /// and remembered per workspace).
    fn find_wiki_image(&mut self, target: &str) -> Option<PathBuf> {
        if let Some(p) = resolve_wiki_target(target, self.file.as_deref(), &[]) {
            return Some(p);
        }
        // The workspace, when it holds the file; else the file's folder.
        let parent = self.file.as_deref().and_then(Path::parent);
        let root = match (&self.workspace, self.file.as_deref()) {
            (Some(ws), Some(file)) if file.starts_with(ws) => ws.clone(),
            _ => parent?.to_path_buf(),
        };
        let direct = root.join(target);
        if direct.is_file() {
            return Some(direct);
        }
        let key = (root.clone(), target.to_string());
        if let Some(hit) = self.wiki_image_cache.get(&key) {
            return hit.clone();
        }
        let name = Path::new(target)
            .file_name()?
            .to_string_lossy()
            .to_lowercase();
        let hit = find_file_named(&root, &name);
        self.wiki_image_cache.insert(key, hit.clone());
        hit
    }
}

fn block_has_wiki(b: &Block) -> bool {
    fn inl(v: &[Inline]) -> bool {
        v.iter().any(|i| match i {
            Inline::Link { url, children } => url.starts_with(WIKI_SCHEME) || inl(children),
            Inline::Image { url, .. } => url.starts_with(WIKI_SCHEME),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => inl(c),
            _ => false,
        })
    }
    match b {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) => inl(inlines),
        Block::Blockquote(blocks) => blocks.iter().any(block_has_wiki),
        Block::Callout { title, blocks, .. } => inl(title) || blocks.iter().any(block_has_wiki),
        Block::List { items, .. } => items.iter().flat_map(|i| &i.blocks).any(block_has_wiki),
        Block::Table { headers, rows, .. } => {
            headers.iter().any(|c| inl(c)) || rows.iter().flatten().any(|c| inl(c))
        }
        Block::Image { url, .. } => url.starts_with(WIKI_SCHEME),
        _ => false,
    }
}

/// Breadth-first search below `root` for a file named `name` (lowercase),
/// skipping hidden folders; bounded by entry count and depth.
fn find_file_named(root: &Path, name: &str) -> Option<PathBuf> {
    let mut queue = std::collections::VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut seen = 0usize;
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > IMAGE_WALK_MAX_ENTRIES {
                return None;
            }
            let file_name = entry.file_name().to_string_lossy().to_lowercase();
            if file_name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < IMAGE_WALK_MAX_DEPTH {
                    queue.push_back((entry.path(), depth + 1));
                }
            } else if file_name == name {
                return Some(entry.path());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_finds_an_attachment_in_a_subfolder_and_skips_hidden_ones() {
        let root = std::env::temp_dir().join(format!("rmdv-wiki-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        struct Dir(PathBuf);
        impl Dir {
            fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Dir(root);
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        std::fs::create_dir_all(dir.path().join("assets/img")).unwrap();
        std::fs::write(dir.path().join(".hidden/pic.png"), b"x").unwrap();
        std::fs::write(dir.path().join("assets/img/Pic.png"), b"x").unwrap();
        assert_eq!(
            find_file_named(dir.path(), "pic.png"),
            Some(dir.path().join("assets/img/Pic.png"))
        );
        assert_eq!(find_file_named(dir.path(), "none.png"), None);
    }
}
