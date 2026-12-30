//! Export as PDF and Print… for the open document (`crate::print`).

use super::*;
use crate::export_html::{free_target, ExportOptions};
use crate::prepare::Kind;
use crate::print::{self, Paper, PaperSize, PdfError};

/// What the worker did.
#[derive(Debug, Clone)]
pub enum Printed {
    /// The PDF is written here.
    Saved(PathBuf),
    /// The browser has the page and opens its print dialog.
    Dialog,
    /// No PDF could be made directly, so the print dialog opens instead.
    DialogForPdf,
}

/// The open document and its look, taken along to the worker.
struct Job {
    path: PathBuf,
    src: String,
    palette: Palette,
    light: Palette,
    line_spacing: theme::LineSpacing,
    offline: bool,
}

impl Job {
    fn page(&self, paper: Paper) -> String {
        print::paper_html(
            &self.src,
            paper,
            print::paper_palette(self.palette, self.light),
            self.line_spacing,
            ExportOptions {
                base_dir: self.path.parent().map(Path::to_path_buf),
                fallback_title: self
                    .path
                    .file_stem()
                    .map(|s| crate::compat::display_file_name(&s.to_string_lossy()).into_owned()),
                offline: self.offline,
                ..Default::default()
            },
        )
    }

    fn print(&self) -> Result<Printed, String> {
        print::open_print_page(|paper| self.page(paper))?;
        Ok(Printed::Dialog)
    }

    fn save_pdf(&self) -> Result<Printed, String> {
        let made = if print::find_browser().is_some() {
            print::to_pdf(
                self.page(Paper::Pdf(PaperSize::of_this_system())),
                self.offline,
            )
        } else {
            Err(PdfError::NoBrowser)
        };
        let Ok(pdf) = made else {
            self.print()?;
            return Ok(Printed::DialogForPdf);
        };
        let out = free_target(&self.path, "pdf", print::is_rmdv_pdf);
        std::fs::write(&out, pdf).map_err(|e| format!("couldn't write {}: {e}", out.display()))?;
        Ok(Printed::Saved(out))
    }
}

impl App {
    pub(super) fn export_pdf(&mut self) -> Task<Message> {
        self.print_work("Making the PDF…", Job::save_pdf)
    }

    pub(super) fn print_document(&mut self) -> Task<Message> {
        self.print_work("Opening the print dialog in your browser…", Job::print)
    }

    /// The open document, or why it cannot be printed.
    fn print_job(&mut self) -> Result<Job, &'static str> {
        let Some(path) = self.file.clone() else {
            return Err("No file open");
        };
        if !matches!(document_kind(Some(path.as_path())), Kind::Markdown) {
            return Err("Only Markdown documents can be printed or saved as PDF");
        }
        // The source view holds the newest text in its editor.
        self.sync_editor_to_source();
        Ok(Job {
            path,
            src: self.source.clone(),
            palette: self.palette,
            light: self
                .palette_of(&self.system_theme(false))
                .with_soft_syntax(self.prefs.soft_syntax),
            line_spacing: self.prefs.line_spacing,
            offline: crate::net::is_offline(),
        })
    }

    fn print_work(
        &mut self,
        starting: &str,
        work: fn(&Job) -> Result<Printed, String>,
    ) -> Task<Message> {
        let job = match self.print_job() {
            Ok(job) => job,
            Err(why) => return self.show_toast(why.into()),
        };
        let toast = self.show_toast(starting.into());
        let work = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || work(&job))
                    .await
                    .map_err(|e| e.to_string())?
            },
            Message::PrintDone,
        );
        Task::batch([toast, work])
    }

    pub(super) fn print_done(&mut self, result: Result<Printed, String>) -> Task<Message> {
        match result {
            Ok(Printed::Saved(path)) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.show_toast_with_action(
                    format!("Exported {name}"),
                    Some(ToastAction {
                        label: "Open".to_string(),
                        message: Message::OpenWithDefaultApp(path),
                    }),
                )
            }
            // The toast from the start says it.
            Ok(Printed::Dialog) => Task::none(),
            Ok(Printed::DialogForPdf) => {
                self.show_toast("Choose “Save as PDF” in the print dialog of your browser".into())
            }
            Err(error) => self.show_error_toast(format!("Printing failed: {error}")),
        }
    }
}
