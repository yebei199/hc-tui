//! Where a pane started by `hc-tui layout run --split` belongs, said by the
//! terminal itself. The core announces a new terminal before anyone can store
//! its place in the layout document; until that write lands, this label is
//! what puts the pane beside its target on every client.
use hc_proto::terminal::Terminal;

/// Removed by the command once the layout document holds the place.
pub(crate) const BESIDE_LABEL: &str = "hc-tui.beside";

/// The split a new pane asked for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Beside {
    /// The address of the pane that is split.
    pub target: String,
    pub vertical: bool,
    /// The share `target` keeps.
    pub ratio: f32,
}

impl Beside {
    /// The label value. The target is written without its machine, because a
    /// split never crosses machines and other cores name that machine
    /// differently.
    pub(crate) fn label(&self) -> String {
        let (_, target) = split_machine(&self.target);
        let direction = if self.vertical { "down" } else { "right" };
        format!("{target} {direction} {}", self.ratio)
    }

    /// The split `terminal` asks for; `None` without a well-formed label.
    pub(crate) fn of(terminal: &Terminal) -> Option<Self> {
        let label = terminal.labels.get(BESIDE_LABEL)?;
        let mut words = label.split(' ');
        let (target, direction, ratio) = (words.next()?, words.next()?, words.next()?);
        if words.next().is_some() || target.is_empty() {
            return None;
        }
        let vertical = match direction {
            "right" => false,
            "down" => true,
            _ => return None,
        };
        let ratio = ratio
            .parse::<f32>()
            .ok()
            .filter(|ratio| *ratio > 0.0 && *ratio < 1.0)?;
        let target = match split_machine(&terminal.address) {
            (Some(machine), _) => format!("{machine}/{target}"),
            (None, _) => target.to_owned(),
        };
        Some(Self {
            target,
            vertical,
            ratio,
        })
    }
}

fn split_machine(address: &str) -> (Option<&str>, &str) {
    match address.split_once('/') {
        Some((machine, terminal)) => (Some(machine), terminal),
        None => (None, address),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::fixture::term;

    fn labelled(address: &str, value: &str) -> Terminal {
        let mut terminal = term(address);
        terminal.labels.insert(BESIDE_LABEL.into(), value.into());
        terminal
    }

    #[test]
    fn a_label_reads_back_on_the_terminals_own_machine() {
        for (target, new) in [("t1", "t2"), ("host-a/t1", "host-a/t2")] {
            let beside = Beside {
                target: target.into(),
                vertical: true,
                ratio: 0.93,
            };
            assert_eq!(beside.label(), "t1 down 0.93");
            assert_eq!(Beside::of(&labelled(new, &beside.label())), Some(beside));
        }
    }

    #[test]
    fn a_malformed_label_places_nothing() {
        for value in [
            "",
            "t1",
            "t1 right",
            "t1 left 0.5",
            "t1 right 0",
            "t1 right 1",
            "t1 right NaN",
            "t1 right 0.5 more",
            " right 0.5",
        ] {
            assert_eq!(Beside::of(&labelled("t2", value)), None, "{value:?}");
        }
        assert_eq!(Beside::of(&term("t2")), None);
    }
}
