//! Opt-in: `hc-tui layout …` against a real core in an isolated scratch
//! session. Ignored by default; run like `real_core_smoke.rs`:
//!
//! ```sh
//! HC_TUI_TEST_CORE=$(command -v hc) \
//!     cargo test -p hc-tui --test real_layout -- --ignored --test-threads=1
//! ```

#![cfg(unix)]

#[path = "../../hc-proto/tests/common/scratch.rs"]
mod scratch;

use hc_proto::client::Client;
use hc_proto::endpoint::Endpoint;
use hc_proto::terminal::ListParams;
use scratch::ScratchCore;
use serde_json::{Value, json};
use std::process::{Command, Output, Stdio};

/// One command in the fixture's own environment; nothing is inherited.
fn layout(scratch: &ScratchCore, args: &[&str]) -> Output {
    let Endpoint::Local(local) = &scratch.endpoint else {
        unreachable!("the scratch core is local");
    };
    Command::new(env!("CARGO_BIN_EXE_hc-tui"))
        .arg("layout")
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", scratch.root.join("home"))
        .env("XDG_STATE_HOME", scratch.root.join("state"))
        .env("XDG_CONFIG_HOME", scratch.root.join("config"))
        .env("XDG_RUNTIME_DIR", scratch.root.join("run"))
        .env("HC_SESSION", &scratch.session)
        .env("HC_SOCKET", &local.socket)
        .stdin(Stdio::null())
        .current_dir(&scratch.work)
        .output()
        .expect("cargo built the binary under test")
}

fn ok(scratch: &ScratchCore, args: &[&str]) -> Value {
    let output = layout(scratch, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    serde_json::from_slice(&output.stdout).expect("a successful command prints one JSON object")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("addresses and ids are JSON strings")
}

#[tokio::test]
#[ignore = "needs HC_TUI_TEST_CORE: a real pinned herdr-core binary"]
async fn real_core_layout_commands() {
    let scratch = ScratchCore::spawn().await;
    let empty = ok(&scratch, &["show"]);
    assert_eq!(empty, json!({"focus": null, "spaces": []}));

    // A workspace with a nested split, built like a migration would.
    let first = ok(&scratch, &["run", "--space", "--name", "acme shop"]);
    let a = text(&first["terminal"]);
    let second = ok(
        &scratch,
        &[
            "run", "--split", a, "right", "--ratio", "0.3", "--title", "editor",
        ],
    );
    let b = text(&second["terminal"]);
    let third = ok(
        &scratch,
        &[
            "run",
            "--split",
            b,
            "down",
            "--ratio",
            "0.93",
            "--env",
            "PROBE=yes",
            "--",
            "sh",
        ],
    );
    let c = text(&third["terminal"]);
    let tab = ok(&scratch, &["run", "--tab", a, "--name", "logs", "--focus"]);
    let d = text(&tab["terminal"]);

    let shown = ok(&scratch, &["show"]);
    assert_eq!(shown["focus"], *d);
    let space = &shown["spaces"][0];
    assert_eq!(space["id"], first["space"]);
    assert_eq!(space["name"], "acme shop");
    assert_eq!(space["folder"], *scratch.work.to_string_lossy());
    assert_eq!(
        space["tabs"][0]["root"],
        json!({"split": "right", "ratio": 0.3, "first": {"terminal": a}, "second":
            {"split": "down", "ratio": 0.93, "first": {"terminal": b}, "second": {"terminal": c}}})
    );
    assert_eq!(space["tabs"][0]["active"], false);
    assert_eq!(space["tabs"][1]["id"], tab["tab"]);
    assert_eq!(space["tabs"][1]["name"], "logs");
    assert_eq!(space["tabs"][1]["active"], true);

    // Kept and labelled like the UI's own, without the placement label.
    let client = Client::connect(&scratch.endpoint, None::<&std::ffi::OsStr>)
        .await
        .unwrap();
    let listed = client
        .terminal_list(ListParams::default())
        .await
        .unwrap()
        .terminals;
    assert_eq!(listed.len(), 4);
    for terminal in &listed {
        assert!(terminal.keep, "{}", terminal.address);
        assert!(terminal.parent.is_none());
        assert!(!terminal.labels.contains_key("hc-tui.beside"));
    }
    let editor = listed.iter().find(|t| t.address == b).unwrap();
    assert_eq!(editor.labels["herdr.title"], "editor");

    ok(&scratch, &["rename", "--tab", c, "tests"]);
    ok(&scratch, &["focus", c]);
    ok(&scratch, &["close", b]);
    let shown = ok(&scratch, &["show"]);
    assert_eq!(shown["focus"], *c);
    assert_eq!(shown["spaces"][0]["tabs"][0]["name"], "tests");
    assert_eq!(
        shown["spaces"][0]["tabs"][0]["root"],
        json!({"split": "right", "ratio": 0.3, "first": {"terminal": a}, "second": {"terminal": c}})
    );

    let gone = layout(&scratch, &["focus", b]);
    assert_eq!(gone.status.code(), Some(1));
    let error: Value = serde_json::from_slice(&gone.stderr).unwrap();
    assert_eq!(error["error"]["kind"], "not_found");

    drop(client);
    scratch.finish().expect("scratch teardown");
}
