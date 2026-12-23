//! `hc-tui layout …`: headless commands over the shared layout, so other
//! programs open tabs, split panes, name and focus things without reading or
//! writing the layout document themselves. They need no terminal, run inside
//! hc terminals and services alike, and never start a core.
//!
//! One command is one connection: read the core's terminals and documents,
//! act through the same [`Store`](crate::operations::Store) the UI uses,
//! print one JSON object. Contract and output shapes: `docs/layout.md`.
mod args;
mod failure;
mod focus;
mod run;
mod session;
mod show;

#[cfg(test)]
mod args_tests;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod upkeep_tests;

pub use failure::Failure;

use crate::cli::Options;
use crate::operations::{Action, Change};
use args::Command;
use hc_proto::endpoint::{self, Endpoint, Env, Platform};
use serde_json::{Value, json};
use session::{Local, Session, Settings};
use std::ffi::OsStr;
use std::io::Write as _;
use std::process::ExitCode;
use std::time::Duration;

/// Connecting and reading the core's state.
const READ: Duration = Duration::from_secs(4);
/// The same over ssh or `docker exec`, which may log in first.
const READ_REMOTE: Duration = Duration::from_secs(15);

/// Help for `hc-tui layout --help`.
pub const HELP: &str = "\
Headless layout commands: open, split, name, close and focus panes from
scripts. No terminal needed, never starts a stopped core.

Usage: hc-tui [--session <NAME>] [--remote <TARGET>] layout <COMMAND>

  show                             Workspaces, tabs and splits in sidebar order
  run <PLACE> [OPTIONS] [-- <PROGRAM> [ARGS]...]
                                   Start a program (default: the shell) in a
                                   new pane. PLACE is one of
      --split <T> right|down [--ratio <R>]   beside T, which keeps share R (0.5)
      --tab <T> [--name <NAME>]              a new tab in T's workspace
      --space [--name <NAME>]                a new workspace
                                   OPTIONS
      --cwd <DIR>    Folder (default: T's; for --space the current one)
      --title <TEXT> The pane's name
      --env <K=V>    Extra environment, repeatable
      --focus        Show it in every connected hc-tui; otherwise nobody's
                     focus moves
  rename --tab <T> <NAME>          Name the tab holding T
  rename --space <T> <NAME>        Name the workspace holding T; an empty NAME
                                   restores the automatic one
  close <T>                        End T and take it out of its tab
  focus <T>                        Show T in every connected hc-tui

T is a terminal address such as t7 (inside a terminal: $HC_TERMINAL_ID).
Prints one JSON object. A failure prints {\"error\":{\"kind\",\"message\"}} on
stderr and exits 1, or 3 when no core runs (kind core_stopped). With a
\"terminal\" in the error that program did start: do not run it again.";

/// Runs one command and prints its result; the process exit code.
pub async fn main(
    options: &Options,
    args: &[String],
    env: &Env,
    platform: &dyn Platform,
) -> ExitCode {
    let output = match args::parse(args) {
        Ok(Command::Help) => Ok(HELP.to_owned()),
        Ok(command) => connect(options, env, platform, &command)
            .await
            .map(|value| value.to_string()),
        Err(failure) => Err(failure),
    };
    match output {
        // A closed pipe is the reader's choice, not a failure of the command.
        Ok(text) => {
            let _ = writeln!(std::io::stdout(), "{text}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            let _ = writeln!(std::io::stderr(), "{}", failure.to_json());
            ExitCode::from(failure.exit_code())
        }
    }
}

/// Runs `command` on the endpoint the options name.
async fn connect(
    options: &Options,
    env: &Env,
    platform: &dyn Platform,
    command: &Command,
) -> Result<Value, Failure> {
    let endpoint = endpoint::resolve(
        env,
        options.session.as_deref(),
        options.remote.as_deref(),
        platform,
    )
    .map_err(|e| Failure::usage(format!("endpoint: {e}")))?;
    let config = crate::config::load(&crate::config::config_path()).config;
    let settings = Settings {
        register_herdr_app: config.experimental.register_herdr_app_terminals,
        local: matches!(endpoint, Endpoint::Local(_)).then(|| Local {
            home: env
                .get(OsStr::new("HOME"))
                .and_then(|home| home.to_str())
                .map(str::to_owned),
            folder: std::env::current_dir().ok(),
        }),
    };
    let rpc = hc_proto::client::shared_rpc(endpoint.clone(), None);
    let sub = hc_proto::watch::subscription_opener(&endpoint, None, Default::default());
    let read = if endpoint.is_remote() {
        READ_REMOTE
    } else {
        READ
    };
    let session = tokio::time::timeout(read, Session::open(rpc, sub, command.target(), settings))
        .await
        .map_err(|_| Failure::timeout("the core did not answer in time; nothing was done"))??;
    perform(&session, command).await
}

/// Everything after the reads, on an open session. Each step bounds itself,
/// so a slow last one cannot hide what the ones before it did.
async fn perform(session: &Session, command: &Command) -> Result<Value, Failure> {
    match command {
        Command::Help => Ok(Value::Null),
        Command::Show => Ok(show::show(session).await),
        Command::Run(request) => run::run(session, request).await,
        Command::RenameTab { terminal, name } => rename_tab(session, terminal, name).await,
        Command::RenameSpace { terminal, name } => rename_space(session, terminal, name).await,
        Command::Close(terminal) => close(session, terminal).await,
        Command::Focus(terminal) => focus::focus(session, terminal).await,
    }
}

async fn rename_tab(session: &Session, terminal: &str, name: &str) -> Result<Value, Failure> {
    let projection = session.project(Some(terminal));
    let edit = session
        .read(&projection, terminal)
        .layout_edit(Change::Name(name.to_owned()))
        .ok_or_else(|| Failure::not_a_pane(terminal))?;
    session.act_on(terminal, Action::Edit(edit)).await?;
    Ok(done(terminal))
}

async fn rename_space(session: &Session, terminal: &str, name: &str) -> Result<Value, Failure> {
    let pane = session.pane_of(terminal)?;
    let projection = session.project(Some(&pane));
    let snapshot = &projection.snapshot;
    let workspace = snapshot
        .workspaces
        .iter()
        .find(|w| Some(&w.workspace_id) == snapshot.focused_workspace_id.as_ref())
        .ok_or_else(|| Failure::not_a_pane(terminal))?;
    let machine = crate::project::machine_of(&pane).map(str::to_owned);
    let (key, mut proposal) = crate::placement::workspace_rename(machine, workspace);
    proposal.name = name.to_owned();
    proposal.custom_label = !name.is_empty();
    session
        .act_on(terminal, Action::RenameSpace { key, proposal })
        .await?;
    Ok(done(terminal))
}

async fn close(session: &Session, terminal: &str) -> Result<Value, Failure> {
    let projection = session.project(Some(terminal));
    let snapshot = &projection.snapshot;
    let pane = snapshot
        .panes
        .iter()
        .find(|pane| pane.pane_id == terminal)
        .ok_or_else(|| Failure::not_a_pane(terminal))?;
    let action = session
        .read(&projection, terminal)
        .close_action(
            None,
            &pane.workspace_id,
            Some(&pane.tab_id),
            vec![terminal.to_owned()],
        )
        .ok_or_else(|| Failure::not_a_pane(terminal))?;
    session.act_on(terminal, action).await?;
    Ok(done(terminal))
}

/// What a command without a result of its own prints.
fn done(terminal: &str) -> Value {
    json!({ "terminal": terminal })
}
