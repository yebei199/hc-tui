//! What a layout edit is built from: facts read from one published view.
use crate::project::layout_key;
use hc_proto::watch::View;
use std::collections::BTreeSet;

/// The layout key of every tab a terminal is labelled into.
pub(crate) fn occupied_tabs(view: &View) -> BTreeSet<String> {
    let terminals = view.inventory.terminals().values();
    terminals
        .map(|terminal| {
            let (space, _) = crate::project::space_of(terminal);
            let tab = crate::project::tab_key_of(terminal);
            let machine = crate::project::machine_of(&terminal.address);
            layout_key(machine, &format!("{space}/{tab}"))
        })
        .collect()
}
