// Derived from herdr src/client/notifications.rs
// (`handle_shell_notification_effects`) and src/sound.rs (`play`)
// (Apache-2.0).
//! Alerts that leave the client: desktop notifications and sound files,
//! each run by a program off the event loop, and the terminal sequences
//! that stand in when no program could deliver one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::{Semaphore, mpsc};

use super::App;
use crate::alert_host::AlertHost;
use crate::config::agent::Agent;
use crate::desktop_notification::DesktopNotification;
use crate::sound::NotificationSound;

/// Sounds playing at once, and notifications waiting for the one before
/// them — as many as the in-app toast queue holds.
const MAX_IN_FLIGHT: usize = super::notifications::MAX_QUEUED_NOTIFICATIONS;

/// How a program's attempt at one alert ended.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AlertOutcome {
    /// A program took it; nothing is left to do.
    Delivered,
    /// No player played the sound: ring the bell instead.
    Bell,
    /// No program showed the notification: ask the terminal instead.
    Terminal(DesktopNotification),
}

/// The programs in flight and the channel their outcomes return on.
pub(super) struct HostAlerts {
    pub(super) host: AlertHost,
    outcome_tx: mpsc::Sender<AlertOutcome>,
    outcome_rx: mpsc::Receiver<AlertOutcome>,
    /// The worker that shows notifications one by one, so two about the
    /// same agent keep their order. Started by the first.
    notifier: Option<mpsc::Sender<DesktopNotification>>,
    players: Arc<Semaphore>,
}

impl HostAlerts {
    pub(super) fn new(host: AlertHost) -> HostAlerts {
        let (outcome_tx, outcome_rx) = mpsc::channel(MAX_IN_FLIGHT);
        HostAlerts {
            host,
            outcome_tx,
            outcome_rx,
            notifier: None,
            players: Arc::new(Semaphore::new(MAX_IN_FLIGHT)),
        }
    }

    /// The next finished alert; pending while there is none.
    pub(super) async fn finished(&mut self) -> AlertOutcome {
        match self.outcome_rx.recv().await {
            Some(outcome) => outcome,
            // Unreachable while `self` holds a sender.
            None => std::future::pending().await,
        }
    }

    /// Queues a desktop notification, or hands it back when there is no
    /// desktop or a hung program has the queue full.
    fn notify(&mut self, notification: DesktopNotification) -> Result<(), DesktopNotification> {
        if !self.host.desktop {
            return Err(notification);
        }
        self.notifier
            .get_or_insert_with(|| spawn_notifier(self.host.clone(), self.outcome_tx.clone()))
            .try_send(notification)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(notification)
                | mpsc::error::TrySendError::Closed(notification) => notification,
            })
    }

    /// Plays `path`. Sounds overlap like the reference's; one more on top
    /// of `MAX_IN_FLIGHT` would add nothing and is dropped.
    fn play(&self, path: PathBuf) {
        let Ok(permit) = Arc::clone(&self.players).try_acquire_owned() else {
            return;
        };
        let host = self.host.clone();
        let outcomes = self.outcome_tx.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let outcome = if crate::sound::play(&host, &path).await {
                AlertOutcome::Delivered
            } else {
                AlertOutcome::Bell
            };
            let _ = outcomes.send(outcome).await;
        });
    }
}

fn spawn_notifier(
    host: AlertHost,
    outcomes: mpsc::Sender<AlertOutcome>,
) -> mpsc::Sender<DesktopNotification> {
    let (queue_tx, mut queue) = mpsc::channel::<DesktopNotification>(MAX_IN_FLIGHT);
    tokio::spawn(async move {
        while let Some(notification) = queue.recv().await {
            let outcome = if notification.show(&host).await {
                AlertOutcome::Delivered
            } else {
                AlertOutcome::Terminal(notification)
            };
            if outcomes.send(outcome).await.is_err() {
                return;
            }
        }
    });
    queue_tx
}

impl App {
    /// `sound.allows` and the env kill-switches, then the configured file;
    /// without one the host bell rings.
    pub(super) fn emit_notification_sound(
        &mut self,
        sound: NotificationSound,
        agent: Option<Agent>,
    ) {
        if self.host_alerts.host.muted || !self.shell.sound.allows(agent) {
            return;
        }
        let config_dir = self.shell.local_config_path.parent();
        match self
            .shell
            .sound
            .path_for(sound, config_dir.unwrap_or(Path::new(".")))
        {
            Some(path) => self.host_alerts.play(path),
            None => self.ring_bell(),
        }
    }

    /// `delivery = "system"`: the desktop, else the outer terminal.
    pub(super) fn emit_system_notification(&mut self, title: String, body: Option<String>) {
        let notification = DesktopNotification { title, body };
        if let Err(notification) = self.host_alerts.notify(notification) {
            self.emit_terminal_notification(&notification.title, notification.body.as_deref());
        }
    }

    /// `delivery = "terminal"`: an OSC 9/99 sequence, if the outer terminal
    /// is known to take one.
    pub(super) fn emit_terminal_notification(&mut self, title: &str, body: Option<&str>) {
        let message = format!("{title}: {}", body.unwrap_or_default());
        let (title, body) = crate::terminal_notify::split_message(&message);
        if let Some(bytes) = crate::terminal_notify::notification_bytes(
            self.notify_backend,
            self.in_tmux,
            title,
            body.filter(|body| !body.is_empty()),
        ) {
            let _ = (self.host_control)(&bytes);
        }
    }

    pub(super) fn on_alert_outcome(&mut self, outcome: AlertOutcome) {
        match outcome {
            AlertOutcome::Delivered => {}
            AlertOutcome::Bell => self.ring_bell(),
            AlertOutcome::Terminal(DesktopNotification { title, body }) => {
                self.emit_terminal_notification(&title, body.as_deref());
            }
        }
    }

    fn ring_bell(&mut self) {
        let _ = (self.host_control)(&crate::terminal_notify::terminal_bells(1));
    }
}
