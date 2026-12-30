use super::*;

struct Vault(PathBuf);

impl Vault {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("rmdv-search-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = Self(dir);
        for (path, text) in files {
            vault.write(path, text.as_bytes());
        }
        vault
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn request(&self, query: &str) -> Request {
        fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.0, &mut files);
        files.sort();
        let corpus = Arc::new(Corpus::default());
        corpus.begin(1);
        Request {
            corpus,
            files,
            root: Some(self.0.clone()),
            query: query.into(),
            seq: 1,
            debounce: false,
        }
    }

    fn search(&self, query: &str) -> VaultResults {
        search(&self.request(query))
    }

    /// Files in result order.
    fn files(&self, query: &str) -> Vec<String> {
        let mut files: Vec<String> = self
            .search(query)
            .hits
            .iter()
            .map(|hit| self.relative(&hit.path))
            .collect();
        files.dedup();
        files
    }

    fn relative(&self, path: &std::path::Path) -> String {
        let path = path.strip_prefix(&self.0).unwrap();
        path.to_string_lossy().replace('\\', "/")
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn words_match_in_any_order_and_place() {
    let vault = Vault::new(
        "words",
        &[
            (
                "both.md",
                "The refresh flow.\n\nfiller\n\nfiller\n\nA token expires.",
            ),
            ("one.md", "Only a token here."),
            ("zh.md", "登入時會更新權杖。\n\n\n\n權杖的設定在這裡。"),
        ],
    );
    assert_eq!(vault.files("token refresh"), ["both.md"]);
    assert_eq!(vault.files("REFRESH Token"), ["both.md"]);
    assert_eq!(vault.files("設定 登入"), ["zh.md"]);
    assert!(vault.files("\"token refresh\"").is_empty());
    assert_eq!(vault.files("\"token expires\""), ["both.md"]);
}

#[test]
fn the_note_about_it_comes_before_notes_that_mention_it() {
    let filler = "Some other sentence about the week.\n".repeat(20);
    let vault = Vault::new(
        "rank",
        &[
            (
                "a-log.md",
                &format!("{filler}deployment came up once\n{filler}"),
            ),
            ("b-inside.md", "redeployments\n"),
            (
                "m-heading.md",
                &format!("# Release\n{filler}## Deployment\n{filler}"),
            ),
            ("z/deployment.md", &format!("# How we ship\n{filler}")),
        ],
    );
    assert_eq!(
        vault.files("deployment"),
        ["z/deployment.md", "m-heading.md", "a-log.md", "b-inside.md"]
    );
}

#[test]
fn a_heading_outranks_many_mentions() {
    let log = "- bought a train token\n\n".repeat(12);
    let vault = Vault::new(
        "heading",
        &[
            ("a-log.md", &log),
            (
                "b-guide.md",
                "# Sign in\n\nIntro.\n\n## Refresh a token\n\nIt expires.",
            ),
        ],
    );
    assert_eq!(vault.files("token"), ["b-guide.md", "a-log.md"]);
}

#[test]
fn words_side_by_side_rank_above_words_apart() {
    let gap = "\n\nfiller text\n\n".repeat(5);
    let vault = Vault::new(
        "near",
        &[
            ("a-apart.md", &format!("rate{gap}limit")),
            ("b-line.md", &format!("the limit on the rate{gap}")),
            ("c-phrase.md", &format!("the rate limit{gap}")),
        ],
    );
    assert_eq!(
        vault.files("rate limit"),
        ["c-phrase.md", "b-line.md", "a-apart.md"]
    );
}

#[test]
fn a_folder_name_completes_a_match_but_is_not_one() {
    let vault = Vault::new(
        "folder",
        &[
            ("clients/acme.md", "invoice"),
            ("clients/other.md", "nothing"),
            ("misc.md", "invoice"),
        ],
    );
    assert_eq!(vault.files("clients invoice"), ["clients/acme.md"]);
    assert!(vault.files("clients").is_empty());
}

#[test]
fn a_file_is_found_by_name_with_or_without_text() {
    let vault = Vault::new("name", &[("roadmap.md", "\n\nQ3 goals\nmore")]);
    vault.write("roadmap.pdf", &[0xff, 0xfe, 0x00]);
    let results = vault.search("roadmap");
    assert_eq!(results.files, 2);
    let hit = |name: &str| {
        results
            .hits
            .iter()
            .find(|hit| hit.path.ends_with(name))
            .unwrap()
    };
    assert_eq!(hit("roadmap.md").line, 3);
    assert_eq!(hit("roadmap.md").context[0].text, "Q3 goals");
    assert!(hit("roadmap.pdf").context.is_empty());
}

#[test]
fn a_misspelled_word_finds_the_closest_one_and_says_so() {
    let vault = Vault::new(
        "typo",
        &[("ops.md", "Our Kubernetes cluster.\n"), ("x.md", "cluster")],
    );
    let results = vault.search("kubrenetes cluster");
    assert_eq!(results.corrected.as_deref(), Some("kubernetes cluster"));
    assert_eq!(results.files, 1);
    let line = &results.hits[0].context[0];
    let marked: Vec<_> = line.ranges.iter().map(|r| &line.text[r.clone()]).collect();
    assert_eq!(marked, ["Kubernetes", "cluster"]);

    // Every word exists: nothing to correct, even though no file has both.
    let vault = Vault::new("typo-none", &[("a.md", "alpha"), ("b.md", "bravo")]);
    let results = vault.search("alpha bravo");
    assert!(results.hits.is_empty() && results.corrected.is_none());
    assert!(vault.search("\"alhpa\"").corrected.is_none());
    assert!(vault.search("alhpa zzzzzzzz").corrected.is_none());
}

#[test]
fn a_hit_says_where_it_is_and_marks_the_words() {
    let text = "# Guide\n\n## Setup\n\nbefore\nRun the needle, then a Needle.\n\nafter\nfar";
    let vault = Vault::new("hit", &[("guide.md", text), ("data.txt", "# x\nneedle")]);
    let results = vault.search("needle");
    assert_eq!((results.matches, results.files), (3, 2));
    let hit = results
        .hits
        .iter()
        .find(|hit| hit.path.ends_with("guide.md"))
        .unwrap();
    assert_eq!((hit.line, hit.file_matches), (6, 2));
    assert_eq!(hit.section, "Guide › Setup");
    // Two lines each way, without the blank one.
    let numbers: Vec<_> = hit.context.iter().map(|line| line.number).collect();
    assert_eq!(numbers, [5, 6, 8]);
    let line = &hit.context[1];
    assert!(line.is_match);
    assert_eq!(line.ranges, [8..14, 23..29]);
}

#[test]
fn neighbouring_hits_do_not_repeat_lines() {
    let vault = Vault::new("repeat", &[("a.md", "needle\none\ntwo\nneedle\nend")]);
    let numbers: Vec<Vec<u32>> = vault
        .search("needle")
        .hits
        .iter()
        .map(|hit| hit.context.iter().map(|line| line.number).collect())
        .collect();
    assert_eq!(numbers, [vec![1, 2, 3], vec![4, 5]]);
}

#[test]
fn totals_count_what_the_cap_leaves_out() {
    let files: Vec<(String, String)> = (0..MAX_HITS + 20)
        .map(|i| (format!("{i:04}.md"), "needle needle".to_string()))
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (&p[..], &t[..])).collect();
    let results = Vault::new("cap", &files).search("needle");
    assert_eq!(results.hits.len(), MAX_HITS);
    assert_eq!(results.files, MAX_HITS + 20);
    assert_eq!(results.matches, 2 * (MAX_HITS + 20));
    assert!(results.truncated);
}

#[test]
fn hits_behind_more_do_not_crowd_out_files() {
    // Each file has far more matching places than it shows up front.
    let text = "needle\n\n\n\n".repeat(40);
    let files: Vec<(String, &str)> = (0..100)
        .map(|i| (format!("{i:03}.md"), &text[..]))
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (&p[..], *t)).collect();
    let hits = Vault::new("crowd", &files).search("needle").hits;
    let up_front: Vec<_> = hits.iter().filter(|hit| !hit.more).collect();
    assert_eq!(up_front.len(), MAX_HITS);
    assert_eq!(hits.len() - up_front.len(), 396, "whole files only");
    let mut listed: Vec<_> = hits.iter().map(|hit| &hit.path).collect();
    listed.dedup();
    assert_eq!(listed.len(), MAX_HITS.div_ceil(FILE_HITS));
    for path in listed {
        assert!(up_front.iter().any(|hit| hit.path == *path));
    }
}

#[test]
fn a_file_changed_on_disk_is_read_again() {
    let vault = Vault::new("stale", &[("a.md", "old words")]);
    let request = vault.request("old");
    assert_eq!(search(&request).files, 1);
    vault.write("a.md", b"new words here");
    assert_eq!(search(&request).files, 0);
    std::fs::remove_file(vault.0.join("a.md")).unwrap();
    let request = Request {
        query: "new".into(),
        ..request
    };
    assert_eq!(search(&request).files, 0);
}

#[test]
fn a_page_rmdv_exported_is_not_searched() {
    let vault = Vault::new("exported", &[]);
    let page = crate::export_html::to_html("needle", &Default::default());
    vault.write("a.html", page.as_bytes());
    vault.write("b.html", b"<p>needle</p>");
    let corpus = Corpus::default();
    assert!(corpus.load(&vault.0.join("a.html")).is_none());
    assert!(corpus.load(&vault.0.join("b.html")).is_some());
}

#[test]
fn oversized_files_are_skipped() {
    let vault = Vault::new("big", &[("ok.md", "needle")]);
    vault.write("big.md", &vec![b'a'; MAX_FILE_BYTES as usize]);
    let corpus = Corpus::default();
    assert!(corpus.load(&vault.0.join("big.md")).is_some());
    vault.write("big.md", &vec![b'a'; MAX_FILE_BYTES as usize + 1]);
    assert!(corpus.load(&vault.0.join("big.md")).is_none());
}

#[test]
fn a_superseded_search_returns_nothing() {
    let vault = Vault::new("superseded", &[("a.md", "needle")]);
    let request = vault.request("needle");
    request.corpus.begin(2);
    let results = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(run(request));
    assert_eq!(results.seq, 1);
    assert!(results.hits.is_empty());
}

#[test]
fn odd_queries_and_texts_do_not_panic() {
    let vault = Vault::new(
        "odd",
        &[
            ("empty.md", ""),
            ("İ.md", "İİİ needle\nİx ẞ ﬁ\u{3000}尾\r\n\r\n"),
            ("nl.md", "\n\n\n"),
        ],
    );
    for query in [
        "",
        " ",
        "\"",
        "\"\"",
        "İ",
        "ẞ",
        "ﬁ 尾",
        "needle İ",
        "- [ ]",
        "\"a\nb\"",
    ] {
        let _ = vault.search(query);
    }
    let results = vault.search("needle");
    let line = &results.hits[0].context[0];
    assert_eq!(&line.text[line.ranges[0].clone()], "needle");
}
