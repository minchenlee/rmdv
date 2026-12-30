//! PDF files and printing, by way of the HTML export and a browser.
//!
//! [`paper_html`] is the export laid out for paper. A Chromium-based browser
//! that is already installed turns it into a PDF without showing a window
//! ([`to_pdf`]); [`open_print_page`] opens it in the default browser with the
//! print dialog up.
//!
//! The browser reads the page from [`Served`], a server on this computer's
//! loopback address, not from a file: a browser installed as a snap or a
//! Flatpak cannot read the temporary folder, and no copy of the note stays
//! behind. The address holds a random token, so other users of the computer
//! cannot guess it.

use crate::export_html::{to_html, AutoLook, ExportOptions, ExportStyle};
use crate::theme::{LineSpacing, Palette, ReadingWidth, Typography};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Names the browser that makes PDF files, before the usual places.
pub const BROWSER_ENV: &str = "RMDV_BROWSER";

/// The agent the browser goes by. It is also the PDF's "Creator", by which
/// [`is_rmdv_pdf`] knows a file it may replace.
const USER_AGENT: &str = concat!("rmdv/", env!("CARGO_PKG_VERSION"));

/// 11 pt body text, from the reader's sizes at 100%.
const BODY_PX: f32 = 11.0 * 96.0 / 72.0;

/// A browser that has not finished by then is stopped.
const PDF_TIMEOUT: Duration = Duration::from_secs(90);

/// How long the page for the print dialog can be loaded.
const PRINT_PAGE_LIFETIME: Duration = Duration::from_secs(120);

/// The sheet a PDF is laid out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum PaperSize {
    #[default]
    A4,
    Letter,
}

impl PaperSize {
    /// Letter where the system's region uses it, A4 everywhere else and
    /// where the region is unknown.
    pub fn of_this_system() -> PaperSize {
        let named = ["LC_ALL", "LC_PAPER", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|v| v.contains('_')));
        // An app started from the Finder has no locale in its environment.
        #[cfg(target_os = "macos")]
        let named = named.or_else(|| {
            let out = Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
                .ok()?;
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        });
        named.map_or(PaperSize::A4, |locale| PaperSize::of_locale(&locale))
    }

    fn of_locale(locale: &str) -> PaperSize {
        let region = locale
            .split(['.', '@'])
            .next()
            .and_then(|l| l.rsplit(['_', '-']).next())
            .unwrap_or_default();
        match region {
            "US" | "CA" | "MX" | "PH" | "CL" | "CO" | "VE" => PaperSize::Letter,
            _ => PaperSize::A4,
        }
    }
}

/// What the page is made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paper {
    /// A PDF: the sheet is set, and pages are numbered.
    Pdf(PaperSize),
    /// The print dialog, which chooses the sheet. The page's one script has
    /// this nonce and opens the dialog.
    Dialog { nonce: String },
}

/// Why there is no PDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfError {
    /// No Chromium-based browser was found.
    NoBrowser,
    /// The browser gave no PDF.
    Browser(String),
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PdfError::NoBrowser => write!(
                f,
                "a PDF needs Chrome, Edge, Brave or Chromium, and none was found \
                 (set {BROWSER_ENV} to its program file)"
            ),
            PdfError::Browser(why) => f.write_str(why),
        }
    }
}

/// `current` as it goes on paper: its own colors, or `light` when it is a
/// dark theme, on a white sheet.
pub fn paper_palette(current: Palette, light: Palette) -> Palette {
    let on_paper = [current, light]
        .into_iter()
        .find(|p| !p.is_dark())
        .unwrap_or(Palette::ONE_LIGHT);
    Palette {
        bg: iced::Color::WHITE,
        ..on_paper
    }
}

/// The export of `src` laid out for `paper`. `opts.style` gives the colors
/// (see [`paper_palette`]); its sizes are replaced by sizes for paper.
pub fn paper_html(
    src: &str,
    paper: Paper,
    palette: Palette,
    line_spacing: LineSpacing,
    opts: ExportOptions,
) -> String {
    let typography = Typography::DEFAULT
        .scaled(BODY_PX / Typography::DEFAULT.body_size)
        .with_line_spacing(line_spacing);
    to_html(
        src,
        &ExportOptions {
            style: Some(ExportStyle::new(palette, typography, ReadingWidth::Full)),
            auto_look: AutoLook::default(),
            paper: Some(paper),
            ..opts
        },
    )
}

/// `html` (from [`paper_html`]) as the bytes of a PDF.
pub fn to_pdf(html: String, offline: bool) -> Result<Vec<u8>, PdfError> {
    let browser = find_browser().ok_or(PdfError::NoBrowser)?;
    pdf_with(&browser, html, offline, PDF_TIMEOUT)
}

fn pdf_with(
    browser: &Path,
    html: String,
    offline: bool,
    timeout: Duration,
) -> Result<Vec<u8>, PdfError> {
    let failed = |what: &str, e: std::io::Error| PdfError::Browser(format!("{what}: {e}"));
    let work = WorkDir::new(browser).map_err(|e| failed("couldn't make a folder", e))?;
    let page = Served::start(html, None).map_err(|e| failed("couldn't hand over the page", e))?;
    let out = work.0.join("out.pdf");
    let mut command = Command::new(browser);
    command
        .args([
            "--headless",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--disable-component-update",
            // The throwaway profile holds no secrets. Without these, the browser
            // may ask for the macOS keychain or a Linux keyring in a dialog.
            "--use-mock-keychain",
            "--password-store=basic",
            "--no-pdf-header-footer",
            "--generate-pdf-document-outline",
        ])
        .arg(format!("--user-agent={USER_AGENT}"))
        // A profile of its own, so that a browser that is open is left alone.
        .arg(format!(
            "--user-data-dir={}",
            work.0.join("profile").display()
        ))
        .arg(format!("--print-to-pdf={}", out.display()));
    if offline {
        command.arg("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1");
    }
    let mut child = command
        .arg(page.url())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(&format!("couldn't start {}", browser.display()), e))?;
    let finished =
        wait(&mut child, timeout).map_err(|e| failed("couldn't wait for the browser", e))?;
    if !finished {
        return Err(PdfError::Browser(format!(
            "the browser took longer than {} seconds",
            timeout.as_secs()
        )));
    }
    match std::fs::read(&out) {
        Ok(pdf) if pdf.starts_with(b"%PDF-") => Ok(pdf),
        _ => Err(PdfError::Browser(format!(
            "{} made no PDF",
            browser.display()
        ))),
    }
}

/// Whether `child` ended within `timeout`; it is stopped otherwise.
fn wait(child: &mut Child, timeout: Duration) -> std::io::Result<bool> {
    let end = Instant::now() + timeout;
    while child.try_wait()?.is_none() {
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(true)
}

/// Opens `src` in the default browser with the print dialog up.
/// `html` gets the page for the nonce it is given.
pub fn open_print_page(html: impl FnOnce(Paper) -> String) -> Result<(), String> {
    let page = html(Paper::Dialog { nonce: token() });
    let served = Served::start(page, Some(PRINT_PAGE_LIFETIME))
        .map_err(|e| format!("couldn't hand over the page: {e}"))?;
    open::that_detached(served.url()).map_err(|e| format!("couldn't open the browser: {e}"))
}

/// The browser that makes PDF files, if there is one.
pub fn find_browser() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os(BROWSER_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(named));
    }
    browser_places().into_iter().find(|p| p.is_file())
}

#[cfg(target_os = "macos")]
fn browser_places() -> Vec<PathBuf> {
    let roots = [
        Some(PathBuf::from("/Applications")),
        dirs::home_dir().map(|h| h.join("Applications")),
    ];
    let apps = [
        "Google Chrome",
        "Microsoft Edge",
        "Brave Browser",
        "Chromium",
        "Vivaldi",
    ];
    apps.iter()
        .flat_map(|app| {
            roots
                .iter()
                .flatten()
                .map(move |root| root.join(format!("{app}.app/Contents/MacOS/{app}")))
        })
        .collect()
}

#[cfg(windows)]
fn browser_places() -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    [
        r"Google\Chrome\Application\chrome.exe",
        r"Microsoft\Edge\Application\msedge.exe",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
        r"Chromium\Application\chrome.exe",
    ]
    .iter()
    .flat_map(|app| roots.iter().map(move |root| root.join(app)))
    .collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn browser_places() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "microsoft-edge-stable",
        "microsoft-edge",
        "brave-browser",
        "vivaldi-stable",
    ]
    .iter()
    .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
    .collect()
}

/// A folder for one browser run, removed with everything in it afterwards.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new(browser: &Path) -> std::io::Result<WorkDir> {
        let dir = work_root(browser).join(format!("rmdv-pdf-{}", token()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        Ok(WorkDir(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // The browser's helpers can write for a moment after it has ended.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The temporary folder. Chromium from the snap store sees another one in its
/// place, so it gets the folder that snaps share with the system.
fn work_root(browser: &Path) -> PathBuf {
    let name = browser.file_name().unwrap_or_default().to_string_lossy();
    if cfg!(target_os = "linux") && name.starts_with("chromium") {
        let snap = dirs::home_dir().map(|h| h.join("snap/chromium/common"));
        if let Some(snap) = snap.filter(|p| p.is_dir()) {
            return snap;
        }
    }
    std::env::temp_dir()
}

/// 128 bits nobody can guess, from the keys the system seeds hash maps with.
fn token() -> String {
    use std::hash::{BuildHasher, RandomState};
    let half = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", half(), half())
}

/// One page on the loopback address, until this is dropped or, with a
/// lifetime, until that is over.
struct Served {
    url: String,
    stop: Option<Arc<AtomicBool>>,
}

impl Served {
    fn start(html: String, lifetime: Option<Duration>) -> std::io::Result<Served> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let path = format!("/{}", token());
        let url = format!("http://127.0.0.1:{}{path}", listener.local_addr()?.port());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let end = lifetime.map(|l| Instant::now() + l);
        let html: Arc<str> = html.into();
        std::thread::Builder::new()
            .name("print-page".into())
            .spawn(move || {
                while !stopped.load(Ordering::Relaxed) && end.is_none_or(|e| Instant::now() < e) {
                    let Ok((stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(15));
                        continue;
                    };
                    // Browsers open connections ahead of need and leave them
                    // idle, so one must not hold up the next.
                    let (html, path) = (html.clone(), path.clone());
                    let _ = std::thread::Builder::new()
                        .name("print-page-answer".into())
                        .spawn(move || {
                            let _ = answer(stream, &path, &html);
                        });
                }
            })?;
        Ok(Served {
            url,
            stop: lifetime.is_none().then_some(stop),
        })
    }

    fn url(&self) -> &str {
        &self.url
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Answers one request: the page at `path`, 404 anywhere else.
fn answer(mut stream: TcpStream, path: &str, html: &str) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut request = Vec::new();
    let mut chunk = [0; 2048];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk)?;
        if n == 0 || request.len() > 64 * 1024 {
            return Ok(());
        }
        request.extend_from_slice(&chunk[..n]);
    }
    let found = request.starts_with(format!("GET {path} ").as_bytes());
    let (status, body) = if found {
        ("200 OK", html)
    } else {
        ("404 Not Found", "")
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

/// Whether `path` is a PDF rmdv made (its "Creator" says so).
pub fn is_rmdv_pdf(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    // The browser writes it among the first objects of the file.
    let mut head = Vec::with_capacity(4096);
    if file.take(4096).read_to_end(&mut head).is_err() {
        return false;
    }
    let mark = b"/Creator (rmdv/";
    head.starts_with(b"%PDF-") && head.windows(mark.len()).any(|w| w == mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(src: &str, paper: Paper, offline: bool) -> String {
        paper_html(
            src,
            paper,
            paper_palette(Palette::DRACULA, Palette::ONE_LIGHT),
            LineSpacing::Default,
            ExportOptions {
                offline,
                ..Default::default()
            },
        )
    }

    fn get(url: &str) -> String {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn paper_is_white_with_the_light_theme_for_a_dark_one() {
        let light = Palette::ONE_LIGHT;
        let p = paper_palette(Palette::DRACULA, light);
        assert_eq!((p.bg, p.fg), (iced::Color::WHITE, light.fg));
        let own = paper_palette(Palette::MAC_LIGHT, light);
        assert_eq!(own.fg, Palette::MAC_LIGHT.fg, "a light theme stays");
        let two_dark = paper_palette(Palette::DRACULA, Palette::NORD);
        assert_eq!(two_dark.fg, light.fg);
    }

    #[test]
    fn a_paper_page_opens_toggles_and_drops_links_to_files() {
        let src = "[a](other.md) [b](https://x.y/) [c](#top) [[Note]]\n\n\
                   <details><summary>More</summary>\n\nInside\n\n</details>\n\n\
                   > [!note]- Folded\n> Text\n\n![r](https://x.y/i.png)\n";
        let html = page(src, Paper::Pdf(PaperSize::Letter), false);
        assert!(
            !html.contains("other.md") && !html.contains("Note.md"),
            "{html}"
        );
        assert!(html.contains("href=\"https://x.y/\"") && html.contains("href=\"#top\""));
        assert_eq!(html.matches("<details").count(), 2);
        assert_eq!(html.matches("\" open><summary").count(), 2, "{html}");
        assert!(!html.contains("loading=\"lazy\""));
        assert!(html.contains("size:letter") && !html.contains("<script"));
    }

    #[test]
    fn only_the_dialog_page_has_a_script_and_it_has_the_nonce() {
        let dialog = Paper::Dialog {
            nonce: "abc".into(),
        };
        for offline in [false, true] {
            let html = page("# T\n", dialog.clone(), offline);
            assert_eq!(html.matches("<script").count(), 1);
            assert!(html.contains("<script nonce=\"abc\">"));
            assert!(html.contains("script-src 'nonce-abc'"));
            assert_eq!(html.contains("img-src data: http: https:"), !offline);
        }
    }

    #[test]
    fn long_words_in_a_table_can_break_and_short_ones_do_not() {
        let word = "a".repeat(40);
        let src = format!("| a | b |\n|-|-|\n| {word} | identifier |\n\n{word}\n");
        let html = page(&src, Paper::Pdf(PaperSize::A4), false);
        assert_eq!(html.matches("<wbr>").count(), 2, "{html}");
        assert!(html.contains("<td>identifier</td>"));
    }

    #[test]
    fn the_page_is_served_only_at_its_address_and_only_while_held() {
        let served = Served::start("<p>é</p>".into(), None).unwrap();
        let ok = get(served.url());
        assert!(ok.starts_with("HTTP/1.1 200 OK") && ok.ends_with("<p>é</p>"));
        let (origin, _) = served.url().rsplit_once('/').unwrap();
        assert!(get(&format!("{origin}/")).starts_with("HTTP/1.1 404"));
        // An idle connection does not hold up the next one.
        let host = origin.strip_prefix("http://").unwrap().to_string();
        let _idle = TcpStream::connect(&host).unwrap();
        assert!(get(served.url()).starts_with("HTTP/1.1 200"));
        drop(served);
        let end = Instant::now() + Duration::from_secs(5);
        while TcpStream::connect(&host).is_ok() {
            assert!(Instant::now() < end, "the server is still there");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_ne!(token(), token());
    }

    #[test]
    fn the_region_picks_the_sheet() {
        for letter in ["en_US.UTF-8", "en_CA", "es-MX"] {
            assert_eq!(PaperSize::of_locale(letter), PaperSize::Letter, "{letter}");
        }
        for a4 in ["zh_TW.UTF-8", "en_GB", "de_DE@euro", "C", ""] {
            assert_eq!(PaperSize::of_locale(a4), PaperSize::A4, "{a4}");
        }
    }

    /// Stand-ins for a browser.
    #[cfg(unix)]
    #[test]
    fn a_browser_that_fails_or_hangs_is_an_error() {
        let run = |browser: &str, ms| {
            pdf_with(
                Path::new(browser),
                "<p>".into(),
                false,
                Duration::from_millis(ms),
            )
        };
        for (browser, ms) in [("/no/such/browser", 5000), ("/bin/false", 5000)] {
            assert!(matches!(run(browser, ms), Err(PdfError::Browser(_))));
        }
        let mut slow = Command::new("sleep").arg("30").spawn().unwrap();
        assert!(!wait(&mut slow, Duration::from_millis(50)).unwrap());
    }
}
