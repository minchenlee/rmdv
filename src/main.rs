use rmdv::app::App;
use rmdv::cli::{self, parse_with_flags, ParsedCli, Stateless};
use rmdv::ipc;
use std::path::PathBuf;
use std::time::Instant;

fn main() -> iced::Result {
    let t0 = Instant::now();
    #[cfg(windows)]
    close_own_console();
    rmdv::bench::set_process_start(t0);

    let (parsed, flags) = match parse_with_flags(std::env::args_os()) {
        Ok(p) => p,
        Err(e) => {
            e.exit();
        }
    };
    let offline = flags.offline || rmdv::net::env_requests_offline();
    if offline {
        rmdv::net::set_offline();
    }

    match parsed {
        ParsedCli::Theme(args) => std::process::exit(run_theme_cmd(&args)),
        ParsedCli::Stateless(Stateless::ListSections { file, pretty }) => {
            std::process::exit(run_list_sections(&file, pretty));
        }
        ParsedCli::Stateless(Stateless::Export {
            file,
            output,
            title,
            theme,
            pdf,
            paper,
        }) => {
            let paper = pdf.then(|| paper.unwrap_or_else(rmdv::print::PaperSize::of_this_system));
            std::process::exit(run_export(
                &file,
                output.as_deref(),
                title,
                theme.as_deref(),
                offline,
                paper,
            ));
        }
        ParsedCli::Empty => {
            let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
            let already = rt.block_on(async {
                ipc::client::try_send(&ipc::Request {
                    id: 1,
                    cmd: ipc::Cmd::Focus,
                })
                .await
                .ok()
                .flatten()
                .is_some()
            });
            if already {
                std::process::exit(0);
            }
            return launch_instance(None);
        }
        ParsedCli::Request(mut req) => {
            // `rmdv -`: spool stdin to a file the instance can open by path.
            if let ipc::Cmd::Open { file, .. } = &mut req.cmd {
                if rmdv::stdin_doc::is_stdin_arg(file) {
                    match rmdv::stdin_doc::spool_stdin() {
                        Ok(path) => *file = path.to_string_lossy().into_owned(),
                        Err(e) => {
                            eprintln!("{}", serde_json::json!({ "error": e }));
                            std::process::exit(1);
                        }
                    }
                }
            }
            // After `-` was read, which is not a path.
            cli::make_paths_absolute(&mut req.cmd);
            let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
            if offline {
                // A running instance must go offline before it is handed the
                // document, or it would fetch its remote images. An instance
                // that refuses (an older rmdv) is not handed the document.
                let off = ipc::Request {
                    id: 1,
                    cmd: ipc::Cmd::Offline,
                };
                match rt.block_on(ipc::client::try_send(&off)) {
                    Ok(Some(resp)) if !resp.ok => {
                        eprintln!(
                            "{}",
                            serde_json::json!({ "error": "the running rmdv cannot go offline; quit it and retry" })
                        );
                        std::process::exit(1);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("{}", serde_json::json!({ "error": e.to_string() }));
                        std::process::exit(2);
                    }
                }
            }
            let result = rt.block_on(ipc::client::try_send(&req));
            match result {
                Ok(Some(resp)) => {
                    print_response(&resp, false);
                    std::process::exit(if resp.ok { 0 } else { 1 });
                }
                Ok(None) => {
                    return launch_instance(Some(req));
                }
                Err(e) => {
                    eprintln!("{}", serde_json::json!({ "error": e.to_string() }));
                    std::process::exit(2);
                }
            }
        }
    }
}

/// Closes the console window that Windows opens for rmdv when it is started
/// from the Start menu or a file. rmdv stays a console program, so that a
/// shell waits for its commands and shows their output. Windows 11 24H2 and
/// later open no window to begin with (`assets/rmdv.exe.manifest`).
#[cfg(windows)]
fn close_own_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleProcessList(ids: *mut u32, len: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    let mut ids = [0u32; 2];
    // SAFETY: `ids` has room for the two entries it is said to have, and
    // nothing has used the console yet.
    unsafe {
        // One process: the console was made for rmdv, not shared with a shell.
        if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == 1 {
            FreeConsole();
        }
    }
}

fn launch_instance(initial: Option<ipc::Request>) -> iced::Result {
    rmdv::crash_log::install();

    // Rapid render bursts (mindmap arrow-nav) churn GBs of multi-MB
    // allocations through malloc; libmalloc's large-entry cache holds the
    // freed pages as empty MALLOC_LARGE regions for ~a minute, so footprint
    // reads hundreds of MB above live heap. The cache knob is read at
    // libmalloc init (before main), so re-exec the GUI process once with it
    // disabled. Respects an explicitly set MallocLargeCache.
    #[cfg(target_os = "macos")]
    if std::env::var_os("MallocLargeCache").is_none() {
        use std::os::unix::process::CommandExt;
        if let Ok(exe) = std::env::current_exe() {
            // `rmdv -` already consumed stdin into a spooled file; hand the
            // replacement process that file instead of the drained pipe.
            let spooled = match &initial {
                Some(ipc::Request {
                    cmd: ipc::Cmd::Open { file, .. },
                    ..
                }) => Some(std::ffi::OsString::from(file)),
                _ => None,
            };
            let args: Vec<std::ffi::OsString> = std::env::args_os()
                .skip(1)
                .map(|a| match &spooled {
                    Some(path) if a == rmdv::stdin_doc::STDIN_ARG => path.clone(),
                    _ => a,
                })
                .collect();
            let err = std::process::Command::new(exe)
                .args(args)
                .env("MallocLargeCache", "0")
                .exec();
            // exec only returns on failure; run without the knob.
            eprintln!("rmdv: malloc-tuning re-exec failed: {err}");
        }
    }

    std::thread::spawn(rmdv::fonts::load);

    let initial_path: Option<PathBuf> = match &initial {
        Some(req) => match &req.cmd {
            ipc::Cmd::Open { file, .. } => Some(PathBuf::from(file)),
            ipc::Cmd::OpenFolder { dir } => Some(PathBuf::from(dir)),
            _ => None,
        },
        None => None,
    };
    let pending_nav = match &initial {
        Some(req) => match &req.cmd {
            ipc::Cmd::Open { line, section, .. } => Some(rmdv::app::PendingNav {
                line: *line,
                section: section.clone(),
                ..Default::default()
            }),
            _ => None,
        },
        None => None,
    };

    // The saved window frame is restored here: on macOS onto the screens'
    // visible areas; elsewhere at its size, centered.
    let prefs = rmdv::prefs::load();
    let window = rmdv::app::launch_window_settings(
        rmdv::macos_vibrancy::launch_transparent(prefs.glass),
        prefs.window,
    );

    iced::application(
        move || {
            let (mut app, task) = App::new(initial_path.clone());
            app.pending_nav = pending_nav.clone();
            (app, task)
        },
        App::update,
        view,
    )
    .title(App::title)
    .theme(App::theme)
    .style(App::app_style)
    .subscription(App::subscription)
    .window(window)
    .default_font(iced::Font::with_name("Inter"))
    .run()
}

/// The reader, once the fonts it is set in are there.
fn view(app: &App) -> iced::Element<'_, rmdv::app::Message> {
    rmdv::fonts::load();
    app.view()
}

fn run_list_sections(file: &std::path::Path, pretty: bool) -> i32 {
    let src = match rmdv::encoding::read_text(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{{\"error\":\"read {}: {}\"}}", file.display(), e);
            return 1;
        }
    };
    let sections = ipc::sections::list_sections(&src);
    let out = if pretty {
        serde_json::to_string_pretty(&sections)
    } else {
        serde_json::to_string(&sections)
    };
    match out {
        Ok(s) => {
            println!("{s}");
            0
        }
        Err(e) => {
            eprintln!("{{\"error\":\"json: {e}\"}}");
            1
        }
    }
}

fn run_export(
    file: &std::path::Path,
    output: Option<&std::path::Path>,
    title: Option<String>,
    theme: Option<&str>,
    offline: bool,
    pdf: Option<rmdv::print::PaperSize>,
) -> i32 {
    use std::io::Write;
    let (style, auto_look) = match rmdv::export_html::style_for_cli(theme) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("rmdv export: {e}");
            return 2;
        }
    };
    let from_stdin = rmdv::stdin_doc::is_stdin_arg(&file.to_string_lossy());
    let to_stdout = match output {
        Some(o) => rmdv::stdin_doc::is_stdin_arg(&o.to_string_lossy()),
        None => from_stdin,
    };
    let (src, base_dir, default_title) = if from_stdin {
        match rmdv::stdin_doc::read_text(std::io::stdin().lock()) {
            Ok(s) => (s, std::env::current_dir().ok(), None),
            Err(e) => {
                eprintln!("rmdv export: {e}");
                return 1;
            }
        }
    } else {
        match rmdv::encoding::read_text(file) {
            Ok(s) => (
                s,
                file.parent().map(std::path::Path::to_path_buf),
                file.file_stem().map(|s| s.to_string_lossy().into_owned()),
            ),
            Err(e) => {
                eprintln!("rmdv export: read {}: {e}", file.display());
                return 1;
            }
        }
    };
    let out = match output {
        Some(o) => o.to_path_buf(),
        None if pdf.is_some() => file.with_extension("pdf"),
        None => rmdv::export_html::default_output(file),
    };
    // A PDF of the same name is more often somebody's document than a page is.
    let picked_name = pdf.is_some() && output.is_none() && !to_stdout;
    if picked_name && out.exists() && !rmdv::print::is_rmdv_pdf(&out) {
        eprintln!(
            "rmdv export: {} is there and rmdv did not make it; name the output with -o",
            out.display()
        );
        return 1;
    }
    let opts = rmdv::export_html::ExportOptions {
        base_dir,
        title,
        fallback_title: default_title,
        offline,
        style,
        auto_look,
        paper: None,
    };
    let bytes = match pdf {
        None => rmdv::export_html::to_html(&src, &opts).into_bytes(),
        Some(size) => {
            let light = opts.auto_look.light;
            let current = opts.style.map_or(light, |s| s.palette);
            let page = rmdv::print::paper_html(
                &src,
                rmdv::print::Paper::Pdf(size),
                rmdv::print::paper_palette(current, light),
                opts.auto_look.line_spacing,
                opts,
            );
            match rmdv::print::to_pdf(page, offline) {
                Ok(pdf) => pdf,
                Err(e) => {
                    eprintln!("rmdv export: {e}");
                    return 1;
                }
            }
        }
    };
    if to_stdout {
        let mut out = std::io::stdout().lock();
        if let Err(e) = out.write_all(&bytes).and_then(|_| out.flush()) {
            eprintln!("rmdv export: write stdout: {e}");
            return 1;
        }
        return 0;
    }
    if same_file(&out, file) {
        eprintln!(
            "rmdv export: refusing to overwrite the input {}",
            file.display()
        );
        return 1;
    }
    if let Err(e) = std::fs::write(&out, bytes) {
        eprintln!("rmdv export: write {}: {e}", out.display());
        return 1;
    }
    println!("{}", out.display());
    0
}

/// Whether two paths name one file (through `..`, absolute paths or links).
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn print_response(resp: &ipc::Response, pretty: bool) {
    let out = if pretty {
        serde_json::to_string_pretty(resp)
    } else {
        serde_json::to_string(resp)
    };
    match out {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("{{\"error\":\"json: {e}\"}}"),
    }
}

fn run_theme_cmd(args: &[String]) -> i32 {
    // The theme CLI reads the config dir directly, so migrate before it does.
    rmdv::config_migrate::run();
    let sub = match args.first().map(String::as_str) {
        Some(s) => s,
        None => {
            eprintln!("usage: rmdv theme <list|dir|import>");
            return 2;
        }
    };
    match sub {
        "list" => {
            for p in rmdv::theme::ThemePreset::ALL {
                println!(
                    "{:24} {:6} builtin",
                    rmdv::theme::preset_slug(p),
                    if p.is_dark() { "dark" } else { "light" }
                );
            }
            for t in rmdv::theme_load::bundled() {
                println!(
                    "{:24} {:6} bundled",
                    t.slug,
                    if t.dark { "dark" } else { "light" }
                );
            }
            let mut errs = Vec::new();
            for t in rmdv::theme_load::discover(&mut errs) {
                println!(
                    "{:24} {:6} custom ({})",
                    t.slug,
                    if t.dark { "dark" } else { "light" },
                    t.path.display()
                );
            }
            for e in errs {
                eprintln!("warning: {e}");
            }
            0
        }
        "dir" => match rmdv::theme_load::themes_dir() {
            Some(d) => {
                println!("{}", d.display());
                0
            }
            None => {
                eprintln!("no config dir on this platform");
                1
            }
        },
        "import" => run_theme_import(&args[1..]),
        other => {
            eprintln!("unknown theme subcommand: {other}");
            2
        }
    }
}

fn run_theme_import(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: rmdv theme import [--base16|--vscode] <path>");
        return 2;
    }
    let (kind, path_str) = match args[0].as_str() {
        "--base16" => ("base16", args.get(1).map(String::as_str)),
        "--vscode" => ("vscode", args.get(1).map(String::as_str)),
        other => ("auto", Some(other)),
    };
    let Some(p) = path_str else {
        eprintln!("missing path");
        return 2;
    };
    let path = PathBuf::from(p);
    let imp = match kind {
        "base16" => rmdv::theme_import::import_base16(&path),
        "vscode" => rmdv::theme_import::import_vscode(&path),
        _ => rmdv::theme_import::import_auto(&path),
    };
    let imp = match imp {
        Ok(v) => v,
        Err(e) => {
            eprintln!("import failed: {e}");
            return 1;
        }
    };
    let dir = match rmdv::theme_load::ensure_themes_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("could not create themes dir: {e}");
            return 1;
        }
    };
    let out = dir.join(format!("{}.toml", imp.slug));
    if let Err(e) = std::fs::write(&out, &imp.toml) {
        eprintln!("write failed: {e}");
        return 1;
    }
    println!("imported \"{}\" -> {}", imp.name, out.display());
    0
}
