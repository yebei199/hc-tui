// Derived from herdr src/platform/linux.rs and src/platform/macos.rs
// (`show_desktop_notification`) (Apache-2.0).
//! Desktop notifications through the platform's own command: `notify-send`
//! on Linux, `terminal-notifier` or AppleScript on macOS.

use crate::alert_host::{AlertHost, succeeds};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DesktopNotification {
    pub title: String,
    pub body: Option<String>,
}

impl DesktopNotification {
    /// Shows it; `false` when no program could.
    pub(crate) async fn show(&self, host: &AlertHost) -> bool {
        let commands = if cfg!(target_os = "macos") {
            self.macos_commands()
        } else {
            vec![self.notify_send()]
        };
        for argv in commands {
            let mut command = host.command(argv[0]);
            command.args(&argv[1..]);
            if succeeds(command).await {
                return true;
            }
        }
        false
    }

    /// The exact argument order is an interface: wrappers of `notify-send`
    /// match on it. `--` keeps a title that starts with a dash a title.
    fn notify_send(&self) -> Vec<&str> {
        let mut command = vec![
            "notify-send",
            "--app-name",
            "Herdr",
            "--",
            self.title.as_str(),
        ];
        command.extend(self.body.as_deref().filter(|body| !body.is_empty()));
        command
    }

    /// herdr also has `terminal-notifier` activate the terminal on a click;
    /// hc-tui's notifications have no click action.
    fn macos_commands(&self) -> Vec<Vec<&str>> {
        let body = self.body.as_deref().unwrap_or_default();
        vec![
            vec![
                "terminal-notifier",
                "-title",
                self.title.as_str(),
                "-message",
                body,
            ],
            vec![
                "/usr/bin/osascript",
                "-e",
                "on run argv",
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
                "-e",
                "end run",
                self.title.as_str(),
                body,
            ],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(title: &str, body: Option<&str>) -> DesktopNotification {
        DesktopNotification {
            title: title.into(),
            body: body.map(str::to_owned),
        }
    }

    #[test]
    fn notify_send_separates_option_like_titles_and_drops_an_empty_body() {
        assert_eq!(
            notification("-danger", Some("body")).notify_send(),
            [
                "notify-send",
                "--app-name",
                "Herdr",
                "--",
                "-danger",
                "body"
            ]
        );
        for body in [None, Some("")] {
            assert_eq!(
                notification("claude finished", body).notify_send(),
                [
                    "notify-send",
                    "--app-name",
                    "Herdr",
                    "--",
                    "claude finished"
                ]
            );
        }
    }

    #[test]
    fn macos_prefers_terminal_notifier_and_passes_text_as_arguments() {
        let notification = notification("a \"quoted\" title", Some("body"));
        let commands = notification.macos_commands();
        assert_eq!(
            commands[0],
            [
                "terminal-notifier",
                "-title",
                "a \"quoted\" title",
                "-message",
                "body"
            ]
        );
        assert_eq!(commands[1][0], "/usr/bin/osascript");
        // The text never becomes part of the script.
        assert_eq!(commands[1][7..], ["a \"quoted\" title", "body"]);
    }
}
