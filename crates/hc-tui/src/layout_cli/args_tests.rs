use super::args::{Command, Place, Run, parse};

fn words(line: &[&str]) -> Vec<String> {
    line.iter().map(|word| (*word).to_owned()).collect()
}

fn parsed(line: &[&str]) -> Command {
    parse(&words(line)).unwrap_or_else(|e| panic!("{line:?}: {}", e.message))
}

fn plain(place: Place) -> Run {
    Run {
        place,
        cwd: None,
        title: None,
        env: vec![],
        focus: false,
        argv: vec![],
    }
}

#[test]
fn a_split_takes_every_option_and_leaves_the_program_alone() {
    assert_eq!(
        parsed(&[
            "run",
            "--split",
            "t7",
            "down",
            "--ratio",
            "0.93",
            "--cwd",
            "/work",
            "--title",
            "status",
            "--env",
            "A=1",
            "--env=B=x=y",
            "--focus",
            "--",
            "top",
            "--help",
            "--",
            "-d",
        ]),
        Command::Run(Run {
            cwd: Some("/work".into()),
            title: Some("status".into()),
            env: vec![("A".into(), "1".into()), ("B".into(), "x=y".into())],
            focus: true,
            argv: words(&["top", "--help", "--", "-d"]),
            ..plain(Place::Split {
                target: "t7".into(),
                vertical: true,
                ratio: 0.93,
            })
        })
    );
}

#[test]
fn a_tab_and_a_workspace_default_to_their_automatic_names() {
    assert_eq!(
        parsed(&["run", "--tab", "host-a/t7"]),
        Command::Run(plain(Place::Tab {
            target: "host-a/t7".into(),
            name: String::new(),
        }))
    );
    assert_eq!(
        parsed(&["run", "--space", "--name", " acme shop "]),
        Command::Run(plain(Place::Space {
            name: "acme shop".into(),
        }))
    );
}

#[test]
fn the_other_commands_name_one_terminal() {
    assert_eq!(parsed(&["show"]), Command::Show);
    assert_eq!(parsed(&["close", "t7"]), Command::Close("t7".into()));
    assert_eq!(parsed(&["focus", "t7"]), Command::Focus("t7".into()));
    assert_eq!(
        parsed(&["rename", "--tab", "t7", "tests"]),
        Command::RenameTab {
            terminal: "t7".into(),
            name: "tests".into(),
        }
    );
    // Blank is empty: the automatic name comes back.
    assert_eq!(
        parsed(&["rename", "--space", "t7", "  "]),
        Command::RenameSpace {
            terminal: "t7".into(),
            name: String::new(),
        }
    );
    for line in [&["--help"][..], &[], &["run", "--help"]] {
        assert_eq!(parsed(line), Command::Help);
    }
}

#[test]
fn a_wrong_command_line_is_a_usage_failure() {
    for line in [
        &["bogus"][..],
        &["show", "t7"],
        &["close"],
        &["close", "t7", "t8"],
        &["focus", ""],
        &["focus", "--now"],
        &["rename", "t7", "name"],
        &["rename", "--tab", "t7"],
        &["run"],
        &["run", "--tab", "t7", "--space"],
        &["run", "--split", "t7"],
        &["run", "--split", "t7", "left"],
        &["run", "--split", "t7", "right", "--name", "x"],
        &["run", "--tab", "t7", "--ratio", "0.5"],
        &["run", "--split", "t7", "right", "--ratio", "0"],
        &["run", "--split", "t7", "right", "--ratio", "1"],
        &["run", "--split", "t7", "right", "--ratio", "NaN"],
        &["run", "--space", "--env", "novalue"],
        &["run", "--space", "--env", "=x"],
        &["run", "--space", "--cwd"],
        &["run", "--space=x"],
        &["run", "--space", "top"],
    ] {
        let failure = parse(&words(line)).expect_err(&format!("{line:?}"));
        assert_eq!(failure.kind, "usage", "{line:?}");
        assert_eq!(failure.exit_code(), 1, "{line:?}");
    }
}
