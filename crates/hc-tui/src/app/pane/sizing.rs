//! Pane allocation, registered-grid tracking, and host-focus control.
use super::*;

pub(super) fn display_facts_with_size(
    host: &HostFacts,
    allocated: (u16, u16),
) -> hc_proto::terminal::Display {
    let mut display = host.display().unwrap_or_default();
    display.size = Some(hc_proto::terminal::InitialSize {
        cols: allocated.0,
        rows: allocated.1,
    });
    display
}

pub(super) fn display_facts(
    host: &HostFacts,
    allocated: (u16, u16),
    include_size: bool,
) -> Option<hc_proto::terminal::Display> {
    let mut display = host.display()?;
    if include_size {
        display.size = Some(hc_proto::terminal::InitialSize {
            cols: allocated.0,
            rows: allocated.1,
        });
    }
    Some(display)
}

impl Pane {
    /// Records the pane's allocated inner area using the default claiming
    /// intent (deliberate local geometry change).
    #[cfg(test)]
    pub(crate) fn allocated(&mut self, cols: u16, rows: u16) {
        self.allocate(cols, rows, SizeIntent::Claim);
    }

    /// Updates the pane's allocated inner area with an explicit sizing intent.
    ///
    /// - Seeding an `Idle` pane records the geometry for the next attach
    ///   without setting disconnected resize flags.
    /// - A `SizeIntent::Passive` update records local geometry and never resizes
    ///   the program: no `RESIZE`, no `allocation_changed_disconnected`, and no
    ///   size facts on the wire that leads. `registered_grid` stays at the last
    ///   size acknowledged by the core.
    /// - A `SizeIntent::Claim` update queues a `RESIZE` on live `Active` /
    ///   `SizeLease` wires and remembers disconnected changes while `Opening`,
    ///   `Down`, or `Gone`.
    pub(crate) fn allocate(&mut self, cols: u16, rows: u16, intent: SizeIntent) {
        let changed = self.allocated != (cols, rows);
        self.allocated = (cols, rows);
        if intent == SizeIntent::Claim {
            self.stated = self.allocated;
        }
        match &mut self.state {
            State::Idle => {}
            State::Opening {
                intent: open_intent,
                ..
            } => {
                if intent == SizeIntent::Claim
                    && (changed || open_intent.size == SizeIntent::Passive)
                {
                    self.allocation_changed_disconnected = true;
                }
            }
            State::Down { .. } | State::Gone { .. } => {
                if changed && intent == SizeIntent::Claim {
                    self.allocation_changed_disconnected = true;
                }
            }
            State::Live(live) => {
                if live.spec.role == Role::Observe {
                    return;
                }
                if intent == SizeIntent::Passive {
                    // The core applies the size facts of the viewer that leads.
                    if live.leads_known && changed && !live.size_owned {
                        self.stated = self.allocated;
                        live.desired_facts =
                            Some(display_facts_with_size(&self.host, self.allocated));
                        self.push_controls();
                    }
                    return;
                }
                if !std::mem::replace(&mut live.size_owned, true) {
                    live.announce_focus(self.outer_focus);
                }
                if changed || live.registered_grid != (cols, rows) || live.core_grid != (cols, rows)
                {
                    if live.registered_grid == (cols, rows) && live.core_grid != (cols, rows) {
                        live.force_size_claim = true;
                    }
                    live.desired_size = Some((cols, rows));
                }
                self.push_controls();
            }
        }
    }

    /// The last layout allocation reported to this pane.
    pub(crate) fn allocated_size(&self) -> (u16, u16) {
        self.allocated
    }

    /// Returns `(terminal, grid)` while this pane actively owns PTY size for
    /// its target (live owned wire or claiming open).
    pub(crate) fn size_owned_grid(&self) -> Option<(&str, (u16, u16))> {
        match &self.state {
            State::Live(live) if live.spec.role != Role::Observe && live.size_owned => Some((
                live.spec.terminal.as_str(),
                live.desired_size.unwrap_or(live.registered_grid),
            )),
            State::Opening {
                spec,
                intent,
                requested_grid,
                ..
            } if spec.role != Role::Observe
                && (intent.size == SizeIntent::Claim || self.allocation_changed_disconnected) =>
            {
                let grid = if self.allocation_changed_disconnected {
                    self.allocated
                } else {
                    *requested_grid
                };
                Some((spec.terminal.as_str(), grid))
            }
            _ => None,
        }
    }

    /// Returns the terminal address when this pane is live on a non-observe
    /// wire without local size ownership (passive attach or foreign resize).
    pub(crate) fn is_passive_size(&self) -> Option<&str> {
        match &self.state {
            State::Live(live) if live.spec.role != Role::Observe && !live.size_owned => {
                Some(live.spec.terminal.as_str())
            }
            _ => None,
        }
    }

    /// Whether an authorized resize is queued locally and has not yet reached
    /// the writer task.
    pub(super) fn has_pending_resize(&self) -> bool {
        let desired = matches!(&self.state, State::Live(live) if live.desired_size.is_some());
        desired
            || self
                .pending
                .iter()
                .any(|item| matches!(item, Pending::Control(Out::Resize(..))))
    }

    /// Outer-terminal focus changed — a real event, never synthetic.
    /// Only the focused (active) attach reports it; observers can't.
    /// While passive (another client may own the terminal's size), positive
    /// focus gains stay recorded locally without sending `FOCUS(true)` until
    /// human input or explicit takeover, and focus loss is forwarded only if
    /// positive focus was delivered on this wire.
    pub fn focused(&mut self, focused: bool) {
        self.outer_focus = Some(focused);
        match &mut self.state {
            State::Opening { intent, .. } if intent.size == SizeIntent::Claim => {
                self.focus_changed_disconnected = true;
            }
            State::Down { .. } | State::Gone { .. } if !focused => {
                self.focus_changed_disconnected = true;
            }
            State::Live(live) if live.spec.role == Role::Active => {
                if live.size_owned {
                    live.desired_focus = Some(focused);
                    self.push_controls();
                } else if !focused && live.positive_focus_sent {
                    live.desired_focus = Some(false);
                    self.push_controls();
                }
            }
            _ => {}
        }
    }
}
