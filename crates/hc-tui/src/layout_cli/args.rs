//! The words after `hc-tui layout`.
use super::failure::Failure;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Command {
    Help,
    Show,
    Run(Run),
    RenameTab { terminal: String, name: String },
    RenameSpace { terminal: String, name: String },
    Close(String),
    Focus(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Run {
    pub place: Place,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub env: Vec<(String, String)>,
    pub focus: bool,
    /// Empty starts the default shell.
    pub argv: Vec<String>,
}

/// Where the new pane goes. An empty name is the automatic one.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Place {
    Split {
        target: String,
        vertical: bool,
        /// The share `target` keeps.
        ratio: f32,
    },
    Tab {
        target: String,
        name: String,
    },
    Space {
        name: String,
    },
}

impl Command {
    /// The terminal the command names.
    pub(super) fn target(&self) -> Option<&str> {
        match self {
            Self::Help | Self::Show => None,
            Self::Run(run) => match &run.place {
                Place::Split { target, .. } | Place::Tab { target, .. } => Some(target),
                Place::Space { .. } => None,
            },
            Self::RenameTab { terminal, .. }
            | Self::RenameSpace { terminal, .. }
            | Self::Close(terminal)
            | Self::Focus(terminal) => Some(terminal),
        }
    }
}

pub(super) fn parse(args: &[String]) -> Result<Command, Failure> {
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    match words.as_slice() {
        [] | ["-h" | "--help", ..] => Ok(Command::Help),
        // Everything after `--` belongs to the program that is started.
        [_, rest @ ..]
            if rest
                .iter()
                .take_while(|word| **word != "--")
                .any(|word| matches!(*word, "-h" | "--help")) =>
        {
            Ok(Command::Help)
        }
        ["show"] => Ok(Command::Show),
        ["run", rest @ ..] => run(rest).map(Command::Run),
        ["rename", "--tab", target, name] => Ok(Command::RenameTab {
            terminal: terminal(target)?,
            name: name.trim().to_owned(),
        }),
        ["rename", "--space", target, name] => Ok(Command::RenameSpace {
            terminal: terminal(target)?,
            name: name.trim().to_owned(),
        }),
        ["close", target] => terminal(target).map(Command::Close),
        ["focus", target] => terminal(target).map(Command::Focus),
        ["show", ..] => Err(Failure::usage("show takes no arguments")),
        ["rename", ..] => Err(Failure::usage("rename --tab|--space <terminal> <name>")),
        ["close", ..] => Err(Failure::usage("close <terminal>")),
        ["focus", ..] => Err(Failure::usage("focus <terminal>")),
        [other, ..] => Err(Failure::usage(format!(
            "unknown layout command '{other}'; see hc-tui layout --help"
        ))),
    }
}

fn terminal(word: &str) -> Result<String, Failure> {
    if word.is_empty() || word.starts_with('-') || word.contains(char::is_whitespace) {
        return Err(Failure::usage(format!(
            "'{word}' is not a terminal address"
        )));
    }
    Ok(word.to_owned())
}

/// The options of `run` as written, before they are checked against the
/// place.
#[derive(Default)]
struct RunWords {
    split: Option<(String, bool)>,
    tab: Option<String>,
    space: bool,
    ratio: Option<f32>,
    name: Option<String>,
    cwd: Option<String>,
    title: Option<String>,
    env: Vec<(String, String)>,
    focus: bool,
}

fn run(words: &[&str]) -> Result<Run, Failure> {
    let (options, argv) = match words.iter().position(|word| *word == "--") {
        Some(at) => (&words[..at], &words[at + 1..]),
        None => words.split_at(words.len()),
    };
    let mut written = RunWords::default();
    let mut options = options.iter().copied();
    while let Some(word) = options.next() {
        // `--name=x` and `--name x` are the same.
        let (flag, mut inline) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (word, None),
        };
        let known = written.take(flag, || {
            inline
                .take()
                .or_else(|| options.next())
                .map(str::to_owned)
                .ok_or_else(|| Failure::usage(format!("{flag} needs a value")))
        })?;
        if !known {
            return Err(Failure::usage(format!(
                "unexpected argument '{word}'; the program goes after --"
            )));
        }
        if inline.is_some() {
            return Err(Failure::usage(format!("{flag} takes no value")));
        }
    }
    Ok(Run {
        place: written.place()?,
        cwd: written.cwd,
        title: written.title,
        env: written.env,
        focus: written.focus,
        argv: argv.iter().map(|word| (*word).to_owned()).collect(),
    })
}

impl RunWords {
    /// Stores the option `flag`; `value` reads the next word that belongs to
    /// it. `false` when `run` has no such option.
    fn take(
        &mut self,
        flag: &str,
        mut value: impl FnMut() -> Result<String, Failure>,
    ) -> Result<bool, Failure> {
        match flag {
            "--split" => {
                let target = terminal(&value()?)?;
                self.split = Some((target, vertical(&value()?)?));
            }
            "--tab" => self.tab = Some(terminal(&value()?)?),
            "--space" => self.space = true,
            "--ratio" => self.ratio = Some(ratio(&value()?)?),
            "--name" => self.name = Some(value()?.trim().to_owned()),
            "--cwd" => self.cwd = Some(value()?),
            "--title" => self.title = Some(value()?),
            "--env" => self.env.push(variable(&value()?)?),
            "--focus" => self.focus = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn place(&self) -> Result<Place, Failure> {
        if self.ratio.is_some() && self.split.is_none() {
            return Err(Failure::usage("--ratio goes with --split"));
        }
        if self.name.is_some() && self.split.is_some() {
            return Err(Failure::usage(
                "--name goes with --tab or --space; --title names a pane",
            ));
        }
        let name = self.name.clone().unwrap_or_default();
        match (&self.split, &self.tab, self.space) {
            (Some((target, vertical)), None, false) => Ok(Place::Split {
                target: target.clone(),
                vertical: *vertical,
                ratio: self.ratio.unwrap_or(0.5),
            }),
            (None, Some(target), false) => Ok(Place::Tab {
                target: target.clone(),
                name,
            }),
            (None, None, true) => Ok(Place::Space { name }),
            _ => Err(Failure::usage(
                "run needs exactly one of --split, --tab and --space",
            )),
        }
    }
}

fn vertical(direction: &str) -> Result<bool, Failure> {
    match direction {
        "right" => Ok(false),
        "down" => Ok(true),
        other => Err(Failure::usage(format!(
            "--split <terminal> right|down, not '{other}'"
        ))),
    }
}

fn ratio(word: &str) -> Result<f32, Failure> {
    word.parse::<f32>()
        .ok()
        .filter(|ratio| *ratio > 0.0 && *ratio < 1.0)
        .ok_or_else(|| Failure::usage(format!("--ratio is between 0 and 1, not '{word}'")))
}

fn variable(word: &str) -> Result<(String, String), Failure> {
    word.split_once('=')
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| Failure::usage(format!("--env takes NAME=value, not '{word}'")))
}
