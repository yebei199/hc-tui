//! One command's connection and the state it read: the same terminals and
//! documents a running client watches, projected by the same code.
use super::failure::Failure;
use crate::operations::{Action, Outcome, Request, Store};
use crate::placement::LayoutRead;
use crate::project::{Projection, machine_of, project};
use hc_proto::client::Client;
use hc_proto::doc::DocGetParams;
use hc_proto::events::SubscribeParams;
use hc_proto::terminal::TerminalParams;
use hc_proto::watch::{DocKey, Document, Link, OpenRpc, OpenSub, SubAttempt, View};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// One layout action, a program start included.
const ACT: Duration = Duration::from_secs(5);
/// Asking why an action failed.
const EXPLAIN: Duration = Duration::from_secs(1);
/// The deepest worker chain followed to the pane it hangs from.
const WORKER_DEPTH: usize = 16;

/// What this process knows and the core does not.
pub(super) struct Settings {
    pub register_herdr_app: bool,
    /// Set when the core runs on this machine.
    pub local: Option<Local>,
}

pub(super) struct Local {
    pub home: Option<String>,
    /// The folder the command was started in.
    pub folder: Option<PathBuf>,
}

pub(super) struct Session {
    pub client: Client,
    pub view: View,
    pub settings: Settings,
    open: OpenRpc,
}

impl Session {
    /// Connects and reads what a client shows, in the order its watcher does:
    /// every terminal the core knows, then the layout documents. `target` says
    /// whose machine's `herdr-app` document matters.
    pub(super) async fn open(
        open: OpenRpc,
        sub: OpenSub,
        target: Option<&str>,
        settings: Settings,
    ) -> Result<Self, Failure> {
        let (client, attempt) = tokio::join!(open(), sub(SubscribeParams::default()));
        let client = client.map_err(|e| Failure::connect(&e))?;
        let subscription = match attempt {
            SubAttempt::Subscribed(subscription) => subscription,
            SubAttempt::Unsupported(reason) => return Err(Failure::unavailable(reason)),
            SubAttempt::Failed(error) => return Err(Failure::unavailable(error.to_string())),
        };
        let machine = target.and_then(machine_of).map(str::to_owned);
        let (own, app) = tokio::join!(
            document(&client, "hc-tui", None),
            document(&client, "herdr-app", machine),
        );
        let view = View {
            link: Link::Online,
            rpc: Link::Online,
            core: Some(client.core().clone()),
            features: client.hello().features.clone(),
            inventory: Arc::new(subscription.inventory()),
            documents: Arc::new([own?, app?].into()),
            ..View::default()
        };
        Ok(Self {
            client,
            view,
            settings,
            open,
        })
    }

    /// The layout with `selected` in focus, which also makes its machine the
    /// one the projection describes.
    pub(super) fn project(&self, selected: Option<&str>) -> Projection {
        project(&self.view, selected)
    }

    pub(super) fn read<'a>(
        &'a self,
        projection: &'a Projection,
        terminal: &'a str,
    ) -> LayoutRead<'a> {
        LayoutRead {
            view: &self.view,
            projection,
            focused: Some(terminal),
        }
    }

    /// The pane `terminal` belongs to: itself, or for a worker without a tab
    /// the pane it was started from, whose workspace the client shows it in.
    pub(super) fn pane_of(&self, terminal: &str) -> Result<String, Failure> {
        let mut at = terminal;
        for _ in 0..WORKER_DEPTH {
            if self.is_pane(at) {
                return Ok(at.to_owned());
            }
            let worker =
                self.view.inventory.get(at).filter(|term| {
                    term.state == "live" && !term.labels.contains_key("herdr.space")
                });
            match worker.and_then(|term| term.parent.as_deref()) {
                Some(parent) => at = parent,
                None => break,
            }
        }
        Err(Failure::not_a_pane(terminal))
    }

    pub(super) fn is_pane(&self, terminal: &str) -> bool {
        self.project(Some(terminal))
            .snapshot
            .panes
            .iter()
            .any(|pane| pane.pane_id == terminal)
    }

    /// Hands one action to the store the client uses. It rebases document
    /// conflicts and replays nothing else.
    pub(super) async fn act(&self, action: Action) -> Result<Outcome, Failure> {
        let mut store = Store::new(Arc::clone(&self.open));
        store
            .submit(Request {
                core: self.client.core().id.clone(),
                action,
            })
            .map_err(Failure::failed)?;
        match tokio::time::timeout(ACT, store.results.recv()).await {
            Ok(Some(result)) => result.map_err(Failure::failed),
            Ok(None) => Err(Failure::failed("The action worker stopped")),
            Err(_) => Err(Failure::timeout(
                "the core did not finish in time; the outcome is unknown and nothing was retried",
            )),
        }
    }

    /// `act`, on a terminal that may have ended since it was read.
    pub(super) async fn act_on(&self, terminal: &str, action: Action) -> Result<Outcome, Failure> {
        let failure = match self.act(action).await {
            Ok(outcome) => return Ok(outcome),
            Err(failure) => failure,
        };
        let params = TerminalParams {
            terminal: terminal.to_owned(),
            caller: None,
        };
        match tokio::time::timeout(EXPLAIN, self.client.terminal_get(params)).await {
            Ok(Err(error)) if failure.is_plain() && error.is_not_found() => {
                Err(Failure::gone(terminal))
            }
            _ => Err(failure),
        }
    }
}

async fn document(
    client: &Client,
    name: &str,
    machine: Option<String>,
) -> Result<(DocKey, Arc<Document>), Failure> {
    let read = client
        .doc_get(DocGetParams {
            name: name.to_owned(),
            on: machine.clone(),
        })
        .await
        .map_err(|e| Failure::call(&e))?;
    let key = DocKey {
        machine,
        name: name.to_owned(),
    };
    let document = Document {
        value: read.value,
        version: read.version,
        read: true,
        ..Document::default()
    };
    Ok((key, Arc::new(document)))
}
