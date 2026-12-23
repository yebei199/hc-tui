//! hc-tui only: which of a pane's two names shows.

/// The name a pane shows: the label given by hand (`herdr.title`), else the
/// title its program reports.
///
/// herdr 0.9.5 reads them the other way round for the sidebar's `pane` token
/// (`src/client/shell/agent_sidebar.rs`) and the pane border
/// (`src/terminal/state.rs::border_label`), while its navigator puts the label
/// first. Swapping the two here restores herdr's order.
pub(crate) fn pane_name<'a>(
    label: Option<&'a str>,
    reported_title: Option<&'a str>,
) -> Option<&'a str> {
    label
        .filter(|label| !label.trim().is_empty())
        .or(reported_title)
}

#[cfg(test)]
#[path = "pane_name_tests.rs"]
mod tests;
