use crate::ipc::{Cmd, FocusBehavior, Mode, Request};
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "rmdv",
    version,
    about = "Lightweight beautiful markdown viewer"
)]
pub struct Cli {
    /// File or directory to open (bare form). `-` reads Markdown from stdin.
    pub target: Option<PathBuf>,
    /// Source line to scroll to (only meaningful with a file target or `goto`).
    #[arg(long)]
    pub line: Option<u32>,
    /// Section path (e.g. "Install/Setup") to scroll to.
    #[arg(long)]
    pub section: Option<String>,
    /// View mode to switch to.
    #[arg(long, value_enum)]
    pub mode: Option<CliMode>,
    /// Pretty-print JSON output (default: compact, one line).
    #[arg(long, global = true)]
    pub pretty: bool,
    /// Raise the window on this nav call (overrides `auto_focus_on_nav`).
    #[arg(long, conflicts_with = "no_focus")]
    pub focus: bool,
    /// Do not raise the window on this nav call (overrides `auto_focus_on_nav`).
    #[arg(long)]
    pub no_focus: bool,
    /// Open no network connection: remote images are not fetched and the
    /// update check is skipped. Also set by `RMDV_OFFLINE=1`.
    #[arg(long, global = true)]
    pub offline: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliMode {
    View,
    Edit,
    Mindmap,
    /// The Mindmap at its folder level (the open folder as one mindmap).
    FullMindmap,
}

impl From<CliMode> for Mode {
    fn from(m: CliMode) -> Self {
        match m {
            CliMode::View => Mode::View,
            CliMode::Edit => Mode::Edit,
            CliMode::Mindmap => Mode::Mindmap,
            CliMode::FullMindmap => Mode::FullMindmap,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Open a file (with optional line/section anchor).
    Open(OpenArgs),
    /// Open a folder (sets the sidebar workspace).
    OpenFolder { dir: PathBuf },
    /// Scroll the current file to a line or section.
    Goto(GotoArgs),
    /// Switch view mode.
    Mode(ModeArgs),
    /// Reveal a file in the sidebar tree.
    Reveal(RevealArgs),
    /// Raise the rmdv window.
    Focus,
    /// Close the rmdv window (quit).
    Close,
    /// Print current state as JSON.
    Current,
    /// Capture the window to a PNG file. Blocks until the file is written.
    Screenshot { path: PathBuf },
    /// Search the open folder and show the results page.
    Search { query: String },
    /// Resize the window to an explicit logical width x height.
    Resize { width: u32, height: u32 },
    /// Show the update banner with a fake version (demos/screenshots).
    DemoBanner { version: String },
    /// List headings of a markdown file as JSON. Stateless — does not require a
    /// running rmdv instance.
    ListSections { file: PathBuf },
    /// Export a Markdown file (or `-` for stdin) as one self-contained HTML
    /// file, or as a PDF. Stateless — does not require a running rmdv instance.
    Export(ExportArgs),
    /// Theme subcommand (existing).
    Theme {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[derive(Debug, Args)]
pub struct OpenArgs {
    pub file: PathBuf,
    #[arg(long)]
    pub line: Option<u32>,
    #[arg(long)]
    pub section: Option<String>,
    #[arg(long, conflicts_with = "no_focus")]
    pub focus: bool,
    #[arg(long)]
    pub no_focus: bool,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Markdown file to export, or `-` to read stdin.
    pub file: PathBuf,
    /// Output path. Defaults to the input with an `.html` extension (`.pdf`
    /// with --pdf), or to stdout when reading stdin. `-` writes to stdout. A
    /// name that ends in `.pdf` writes a PDF.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Page title. Defaults to the first heading, then the file name.
    #[arg(long)]
    pub title: Option<String>,
    /// Theme to copy (a `rmdv theme list` slug), or `auto` to follow the
    /// reader's light/dark setting. Defaults to the theme rmdv uses.
    /// A PDF always has a light theme on white.
    #[arg(long)]
    pub theme: Option<String>,
    /// Write a PDF. Needs Chrome, Edge, Brave or Chromium; `RMDV_BROWSER`
    /// names another place for it.
    #[arg(long)]
    pub pdf: bool,
    /// Paper size of a PDF. Defaults to the one your region uses.
    #[arg(long, value_enum)]
    pub paper: Option<crate::print::PaperSize>,
}

impl ExportArgs {
    /// Whether to write a PDF: asked for, or named so.
    fn wants_pdf(&self) -> bool {
        self.pdf
            || self
                .output
                .as_deref()
                .and_then(std::path::Path::extension)
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    }
}

#[derive(Debug, Args)]
pub struct GotoArgs {
    #[arg(long)]
    pub line: Option<u32>,
    #[arg(long)]
    pub section: Option<String>,
    #[arg(long, conflicts_with = "no_focus")]
    pub focus: bool,
    #[arg(long)]
    pub no_focus: bool,
}

#[derive(Debug, Args)]
pub struct ModeArgs {
    #[arg(value_enum)]
    pub mode: CliMode,
    #[arg(long, conflicts_with = "no_focus")]
    pub focus: bool,
    #[arg(long)]
    pub no_focus: bool,
}

#[derive(Debug, Args)]
pub struct RevealArgs {
    pub file: PathBuf,
    #[arg(long, conflicts_with = "no_focus")]
    pub focus: bool,
    #[arg(long)]
    pub no_focus: bool,
}

#[derive(Debug)]
pub enum ParsedCli {
    /// Bare `rmdv` invocation, no args. Launch instance idle, or focus running one.
    Empty,
    /// Stateless subcommand — runs without an instance and exits.
    Stateless(Stateless),
    /// Theme passthrough — handed to existing `run_theme_cmd`.
    Theme(Vec<String>),
    /// A request to forward to (or apply on startup of) the instance.
    Request(Request),
}

#[derive(Debug)]
pub enum Stateless {
    ListSections {
        file: PathBuf,
        pretty: bool,
    },
    Export {
        file: PathBuf,
        output: Option<PathBuf>,
        title: Option<String>,
        theme: Option<String>,
        /// Write a PDF, on this paper or on the region's.
        pdf: bool,
        paper: Option<crate::print::PaperSize>,
    },
}

/// Flags that change how the process runs rather than what it asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlobalFlags {
    /// `--offline`: open no network connection.
    pub offline: bool,
}

/// Map paired `--focus` / `--no-focus` flags to a [`FocusBehavior`].
/// Clap's `conflicts_with` rules out the both-true case.
pub fn focus_behavior(focus: bool, no_focus: bool) -> FocusBehavior {
    match (focus, no_focus) {
        (true, false) => FocusBehavior::Force,
        (false, true) => FocusBehavior::Suppress,
        _ => FocusBehavior::Default,
    }
}

/// Parse argv into a `ParsedCli`. The `id` of any emitted Request is `1`
/// (single-shot client).
pub fn parse_from<I, S>(argv: I) -> Result<ParsedCli, clap::Error>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString> + Clone,
{
    parse_with_flags(argv).map(|(parsed, _)| parsed)
}

/// Like [`parse_from`], also returning the process-level [`GlobalFlags`].
pub fn parse_with_flags<I, S>(argv: I) -> Result<(ParsedCli, GlobalFlags), clap::Error>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString> + Clone,
{
    let cli = Cli::try_parse_from(argv)?;
    let flags = GlobalFlags {
        offline: cli.offline,
    };
    Ok((to_parsed(cli), flags))
}

fn to_parsed(cli: Cli) -> ParsedCli {
    if let Some(cmd) = cli.command {
        return match cmd {
            Command::Open(o) => req(Cmd::Open {
                file: path_to_string(o.file),
                line: o.line,
                section: o.section,
                focus: focus_behavior(o.focus, o.no_focus),
            }),
            Command::OpenFolder { dir } => req(Cmd::OpenFolder {
                dir: path_to_string(dir),
            }),
            Command::Goto(g) => req(Cmd::Goto {
                line: g.line,
                section: g.section,
                focus: focus_behavior(g.focus, g.no_focus),
            }),
            Command::Mode(m) => req(Cmd::Mode {
                mode: m.mode.into(),
                focus: focus_behavior(m.focus, m.no_focus),
            }),
            Command::Reveal(r) => req(Cmd::Reveal {
                file: path_to_string(r.file),
                focus: focus_behavior(r.focus, r.no_focus),
            }),
            Command::Focus => req(Cmd::Focus),
            Command::Close => req(Cmd::Close),
            Command::Current => req(Cmd::Current),
            Command::Screenshot { path } => req(Cmd::Screenshot {
                path: path_to_string(path),
            }),
            Command::Resize { width, height } => req(Cmd::Resize { width, height }),
            Command::Search { query } => req(Cmd::Search { query }),
            Command::DemoBanner { version } => req(Cmd::DemoBanner { version }),
            Command::ListSections { file } => ParsedCli::Stateless(Stateless::ListSections {
                file,
                pretty: cli.pretty,
            }),
            Command::Export(e) => ParsedCli::Stateless(Stateless::Export {
                pdf: e.wants_pdf(),
                paper: e.paper,
                file: e.file,
                output: e.output,
                title: e.title,
                theme: e.theme,
            }),
            Command::Theme { args } => {
                // `theme set <slug>` drives the running instance via IPC; the
                // rest (list/dir/import) stay stateless passthrough.
                if args.len() == 2 && args[0] == "set" {
                    req(Cmd::Theme {
                        slug: args[1].clone(),
                    })
                } else {
                    ParsedCli::Theme(args)
                }
            }
        };
    }
    match cli.target {
        None => ParsedCli::Empty,
        Some(path) => {
            let cmd = if path.is_dir() {
                Cmd::OpenFolder {
                    dir: path_to_string(path),
                }
            } else {
                Cmd::Open {
                    file: path_to_string(path),
                    line: cli.line,
                    section: cli.section,
                    focus: focus_behavior(cli.focus, cli.no_focus),
                }
            };
            req(cmd)
        }
    }
}

fn req(cmd: Cmd) -> ParsedCli {
    ParsedCli::Request(Request { id: 1, cmd })
}

/// Make the paths of `cmd` absolute. The window that answers it may have been
/// started in another folder, where a relative path means something else.
pub fn make_paths_absolute(cmd: &mut Cmd) {
    let path = match cmd {
        Cmd::Open { file, .. } | Cmd::Reveal { file, .. } => file,
        Cmd::OpenFolder { dir } => dir,
        Cmd::Screenshot { path } => path,
        _ => return,
    };
    if let Ok(absolute) = std::path::absolute(&*path) {
        *path = path_to_string(absolute);
    }
}

fn path_to_string(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_means_the_callers_folder() {
        let here = std::env::current_dir().unwrap();
        let mut cmd = Cmd::OpenFolder {
            dir: "docs/plans".into(),
        };
        make_paths_absolute(&mut cmd);
        let Cmd::OpenFolder { dir } = &cmd else {
            unreachable!()
        };
        assert_eq!(PathBuf::from(dir), here.join("docs/plans"));

        let absolute = cmd.clone();
        make_paths_absolute(&mut cmd);
        assert_eq!(cmd, absolute, "an absolute path stays");
    }

    #[test]
    fn a_pdf_is_asked_for_by_flag_or_by_name() {
        let pdf = |args: &[&str]| {
            let argv = ["rmdv", "export", "n.md"].iter().chain(args);
            match parse_from(argv.copied()).unwrap() {
                ParsedCli::Stateless(Stateless::Export { pdf, paper, .. }) => (pdf, paper),
                other => panic!("{other:?}"),
            }
        };
        let letter = Some(crate::print::PaperSize::Letter);
        assert_eq!(pdf(&[]), (false, None));
        assert_eq!(pdf(&["-o", "x.html"]), (false, None));
        assert_eq!(pdf(&["--pdf", "--paper", "letter"]), (true, letter));
        assert_eq!(pdf(&["-o", "x.PDF"]), (true, None));
    }
}
