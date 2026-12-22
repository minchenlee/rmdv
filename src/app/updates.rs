//! Looking for a new version: at launch, every few hours while the app stays
//! open, and when the person asks. Downloading and installing live in
//! [`crate::update`].

use super::*;
use crate::update::{self, Outcome};

impl App {
    pub(super) fn check_for_update(&mut self, manual: bool) -> Task<Message> {
        let check = Task::perform(update::check(), move |result| Message::UpdateChecked {
            manual,
            result: result.map_err(|e| format!("{e:#}")),
        });
        if manual {
            Task::batch([self.show_toast("Checking for updates…".into()), check])
        } else {
            check
        }
    }

    pub(super) fn update_checked(
        &mut self,
        manual: bool,
        result: Result<Option<Outcome>, String>,
    ) -> Task<Message> {
        // The app's own checks go on; one the person asked for is extra.
        let next = match &result {
            _ if manual => Task::none(),
            Ok(None) if !crate::net::is_offline() => Task::none(),
            Ok(Some(_)) => next_check(update::CHECK_EVERY),
            Ok(None) | Err(_) => next_check(update::RETRY_AFTER),
        };
        let found = match result {
            Ok(Some(Outcome::Ready(ready))) => {
                if manual || self.update_later.as_ref() != Some(&ready.version) {
                    self.pending_update = Some(ready);
                }
                Task::none()
            }
            Ok(Some(Outcome::Elsewhere {
                version,
                url,
                packaged,
            })) => {
                let told = self.update_later.as_ref() == Some(&version);
                if manual || (packaged && !told) {
                    self.update_later = Some(version.clone());
                    self.show_toast_with_action(
                        format!("rmdv {version} is available"),
                        Some(ToastAction {
                            label: "Download".into(),
                            message: Message::OpenLink(url),
                        }),
                    )
                } else {
                    Task::none()
                }
            }
            Ok(Some(Outcome::UpToDate)) if manual => self.show_toast(format!(
                "rmdv {} is the latest version",
                env!("CARGO_PKG_VERSION")
            )),
            Ok(None) if manual && crate::net::is_offline() => {
                self.show_toast("Offline mode is on; no update check was made".into())
            }
            Ok(None) if manual => self.show_toast_with_action(
                "rmdv has no in-app updates on this system".into(),
                Some(ToastAction {
                    label: "Releases".into(),
                    message: Message::OpenLink(update::RELEASES_URL.into()),
                }),
            ),
            Err(error) if manual => {
                self.show_error_toast(format!("Couldn't check for updates: {error}"))
            }
            _ => Task::none(),
        };
        Task::batch([next, found])
    }
}

fn next_check(after: std::time::Duration) -> Task<Message> {
    Task::perform(async move { tokio::time::sleep(after).await }, |()| {
        Message::CheckForUpdate { manual: false }
    })
}
