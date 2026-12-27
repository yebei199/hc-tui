//! Zero-config tiled terminal sizing ownership and local-vs-shared layout tracking.
//!
//! Each client tracks which terminals it currently owns for PTY sizing (ones
//! created locally or explicitly claimed via human input / `take_control`,
//! with no foreign size change observed since). Single-client creations,
//! window resizes, sidebar drags, splits, and tab switches resize seamlessly,
//! while viewing or resizing around another client's terminal stays passive
//! until the user types or clicks to take control. An owned terminal follows
//! its pane whoever changed the layout.
use std::collections::{BTreeMap, BTreeSet};

use super::pane::{OpenIntent, Pane, SizeIntent};
use super::*;
use crate::operations::LocalLayoutEffect;

/// A confirmed local layout mutation waiting for its target terminal to enter
/// the inventory (or ready to apply on the next reconciliation pass).
#[derive(Debug, Clone)]
pub(super) struct PendingLocalEffect {
    pub core: String,
    pub focus: Option<String>,
    pub claim_focus: bool,
    pub close_next: Option<String>,
    pub closed: Vec<String>,
    pub geometry_changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OwnedSize {
    /// Grid last requested on the wire by this client.
    requested: (u16, u16),
    /// Previous inventory grid before our latest request, retained while the
    /// watcher inventory may still report the pre-resize grid.
    previous: Option<(u16, u16)>,
    /// The focused wire opened at a new size; the silent size holder of the
    /// terminal still has the old one, which would count once that wire goes.
    holder_lags: bool,
}

/// Whether anyone used this window yet. A window a person just opened sizes
/// nothing before that: it often gets another size right after it opened, and
/// a program resized twice can miss both changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Usage {
    /// Just opened and not used.
    Untouched,
    /// Used for the first time, and no terminal was shown since.
    FirstUse,
    /// Used before, or a client that restarted itself.
    Used,
}

/// Tracks per-terminal PTY size ownership and pending local layout intent.
#[derive(Debug)]
pub(super) struct SizingState {
    core_id: Option<String>,
    owned: BTreeMap<String, OwnedSize>,
    claim_next: BTreeSet<String>,
    /// Shown at the first use before their screen arrived. The width of a pane
    /// depends on its screen, so they are claimed when it does, once.
    claim_painted: BTreeSet<String>,
    local_geometry: bool,
    local_layout_geometry: bool,
    usage: Usage,
    /// The window size whose resize was the first use, until its event passed.
    first_size: Option<(u16, u16)>,
    local_focus_epoch: u64,
    submitted_epochs: BTreeMap<u64, u64>,
    pub(super) pending_effect: Option<PendingLocalEffect>,
}

impl SizingState {
    pub(super) fn new() -> Self {
        Self {
            core_id: None,
            owned: BTreeMap::new(),
            claim_next: BTreeSet::new(),
            claim_painted: BTreeSet::new(),
            local_geometry: false,
            local_layout_geometry: false,
            usage: Usage::Used,
            first_size: None,
            local_focus_epoch: 0,
            submitted_epochs: BTreeMap::new(),
            pending_effect: None,
        }
    }

    /// Deliberate local focus action (tab/pane/workspace/agent navigation,
    /// click, or confirmed local action). Supersedes any older pending
    /// creation focus so a late RPC result cannot steal focus back.
    ///
    /// Switching to an existing terminal claims size only if this client still
    /// owns that terminal's size; unowned terminals open passively.
    pub(super) fn authorize_local_focus(&mut self) {
        self.local_geometry = true;
        self.local_focus_epoch = self.local_focus_epoch.saturating_add(1);
        if let Some(effect) = &mut self.pending_effect {
            effect.focus = None;
            effect.claim_focus = false;
        }
    }

    /// Whether the user, or a program on their behalf, ever chose a focus.
    pub(super) fn chose_focus(&self) -> bool {
        self.local_focus_epoch > 0
    }

    /// Authorizes a specific terminal (new tab/workspace/split, kept worker,
    /// or local zoom target) to claim PTY size immediately on its next open.
    pub(super) fn authorize_claim_terminal(&mut self, terminal: &str) {
        self.claim_next.insert(terminal.to_owned());
    }

    /// Deliberate local geometry action (host resize, sidebar toggle/drag,
    /// chrome-layout reload). Resizes terminals currently owned by this client
    /// without stealing foreign-owned panes.
    pub(super) fn authorize_local_geometry(&mut self) {
        self.local_geometry = true;
    }

    /// A person just opened this window.
    pub(super) fn open_window(&mut self) {
        self.usage = Usage::Untouched;
    }

    /// Whether the window of `open_window` waits for its first use.
    pub(super) fn untouched(&self) -> bool {
        self.usage == Usage::Untouched
    }

    /// The window was used: it takes over what it shows, or what it shows
    /// first when nothing has arrived yet.
    pub(super) fn use_window(&mut self, resized: Option<(u16, u16)>) {
        self.local_geometry = true;
        self.first_size = resized;
        self.usage = Usage::FirstUse;
    }

    /// The host window was resized. The resize that was the first use claimed
    /// its size already, and may not take it back from somebody since.
    pub(super) fn host_resized(&mut self, size: (u16, u16)) {
        if self.first_size.take() != Some(size) {
            self.authorize_local_geometry();
        }
    }

    /// Whether the first use still waits for a terminal. The window counts as
    /// focused that long: some hosts pass the wheel to one that is not.
    pub(super) fn first_use(&self) -> bool {
        self.usage == Usage::FirstUse
    }

    /// Another window may be used while this one still waits for a terminal or
    /// its screen. The next focus claims them.
    pub(super) fn lose_focus(&mut self) {
        self.claim_painted.clear();
        if self.first_use() {
            self.usage = Usage::Used;
        }
    }

    /// Explicit local layout mutation on the focused tab (split, ratio drag,
    /// zoom, or local close). Authorizes sizing the visible panes of that tab
    /// once the write settles.
    pub(super) fn authorize_local_layout_geometry(&mut self) {
        self.local_geometry = true;
        self.local_layout_geometry = true;
    }

    pub(super) fn record_submit(&mut self, seq: u64) {
        self.submitted_epochs.insert(seq, self.local_focus_epoch);
    }

    pub(super) fn record_written(&mut self, seq: u64, core: String, mut effect: LocalLayoutEffect) {
        let submitted = self.submitted_epochs.remove(&seq);
        if submitted.is_some_and(|epoch| epoch < self.local_focus_epoch) {
            // A newer intentional local selection already superseded this
            // operation's focus target; keep geometry/close effects only.
            effect.focus = None;
            effect.claim_focus = false;
        }
        if effect.geometry_changed {
            self.authorize_local_layout_geometry();
        }
        if effect.claim_focus
            && let Some(target) = &effect.focus
        {
            self.claim_next.insert(target.clone());
        }
        if effect.focus.is_some() || !effect.closed.is_empty() || effect.geometry_changed {
            self.pending_effect = Some(PendingLocalEffect {
                core,
                focus: effect.focus,
                claim_focus: effect.claim_focus,
                close_next: effect.close_next,
                closed: effect.closed,
                geometry_changed: effect.geometry_changed,
            });
        }
    }

    pub(super) fn complete_non_written(&mut self, seq: u64) {
        self.submitted_epochs.remove(&seq);
    }

    pub(super) fn on_action_failed(&mut self, seq: u64) {
        self.submitted_epochs.remove(&seq);
        self.pending_effect = None;
    }

    pub(super) fn on_worker_stopped(&mut self) {
        self.submitted_epochs.clear();
        self.pending_effect = None;
    }

    pub(super) fn fence_core(&mut self, current: Option<&str>) {
        match (&self.core_id, current) {
            (Some(old), Some(new)) if old == new => {}
            (None, Some(new)) => {
                self.core_id = Some(new.to_owned());
            }
            (None, None) => {}
            _ => {
                self.core_id = current.map(str::to_owned);
                self.owned.clear();
                self.claim_next.clear();
                self.claim_painted.clear();
                self.submitted_epochs.clear();
                self.pending_effect = None;
            }
        }
    }

    /// Reconciles local size ownership with the active pane, background size
    /// leases, and watcher inventory. The active pane is authoritative over
    /// any lagging `SizeLease` for the same terminal.
    pub(super) fn sync_ownership(
        &mut self,
        pane: &Pane,
        leases: &BTreeMap<String, Pane>,
        view: &View,
    ) {
        let mut live_owned = BTreeSet::new();
        let focused_target = pane.target().map(str::to_owned);

        let mut observe_pane = |p: &Pane| {
            if let Some((id, grid)) = p.size_owned_grid() {
                live_owned.insert(id.to_owned());
                self.record_claimed(id, grid, view);
            } else if let Some(id) = p.is_passive_size()
                && !live_owned.contains(id)
            {
                self.owned.remove(id);
            }
        };

        observe_pane(pane);
        for (id, lease) in leases {
            if focused_target.as_deref() == Some(id.as_str()) {
                continue;
            }
            observe_pane(lease);
        }

        self.owned.retain(|id, entry| {
            if live_owned.contains(id) {
                return true;
            }
            let Some(term) = view.inventory.get(id) else {
                return false;
            };
            let inv_grid = (term.cols.max(1), term.rows.max(1));
            if inv_grid == entry.requested {
                entry.previous = None;
                true
            } else {
                entry.previous == Some(inv_grid)
            }
        });
    }

    /// Records that this client actively claimed `terminal` at `grid`.
    pub(super) fn record_claimed(&mut self, terminal: &str, grid: (u16, u16), view: &View) {
        let inv_grid = view
            .inventory
            .get(terminal)
            .map(|term| (term.cols.max(1), term.rows.max(1)));
        match self.owned.get_mut(terminal) {
            Some(entry) => {
                if entry.requested != grid {
                    entry.previous = Some(entry.requested);
                    entry.requested = grid;
                } else if inv_grid == Some(grid) {
                    entry.previous = None;
                }
            }
            None => {
                self.owned.insert(
                    terminal.to_owned(),
                    OwnedSize {
                        requested: grid,
                        previous: inv_grid.filter(|&g| g != grid),
                        holder_lags: false,
                    },
                );
            }
        }
    }

    /// Consumes the pending focus intent for an active-pane retarget.
    /// Claims only when `target` is newly created/authorized or already
    /// locally size-owned: whatever moved the focus there, no other client
    /// sizes it.
    pub(super) fn take_active_open_intent(
        &mut self,
        target: Option<&str>,
        alloc: (u16, u16),
        view: &View,
    ) -> OpenIntent {
        let Some(target) = target else {
            return OpenIntent::PASSIVE;
        };
        let authorized = self.claim_next.remove(target);
        if self.untouched() && !authorized {
            return OpenIntent::PASSIVE;
        }
        let owned = self.owned.get(target).map(|size| size.requested);
        if authorized || owned.is_some() {
            self.record_claimed(target, alloc, view);
            if let Some(entry) = self.owned.get_mut(target) {
                entry.holder_lags |= owned.is_some_and(|size| size != alloc);
            }
            OpenIntent::LOCAL
        } else {
            OpenIntent::PASSIVE
        }
    }

    /// Per-pane sizing and new-lease open intent for one visible tiled pane.
    /// The window that has the focus decides the size: `window_focused` turns
    /// each local geometry action, gaining the focus included, into a claim on
    /// everything shown, whoever sized it before. It is no claim by itself:
    /// two windows on two computers can both believe they have the focus.
    /// `painted` says that the pane's screen arrived.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tiled_pane_intent(
        &mut self,
        id: &str,
        alloc: (u16, u16),
        settling: bool,
        window_focused: bool,
        painted: bool,
        view: &View,
    ) -> (SizeIntent, OpenIntent) {
        if settling {
            return (SizeIntent::Passive, OpenIntent::PASSIVE);
        }
        let authorized = self.claim_next.remove(id);
        if self.first_use() && window_focused && !painted {
            self.claim_painted.insert(id.to_owned());
        }
        let awaited = self.claim_painted.contains(id);
        if !authorized && (self.untouched() || awaited && !painted) {
            return (SizeIntent::Passive, OpenIntent::PASSIVE);
        }
        self.claim_painted.remove(id);
        // Whatever resized the pane (this client, another one, a headless
        // command or a neighbour that ended), the owner's terminal follows.
        // A pane sized by another client stays passive.
        let follows = self.owned.get_mut(id).is_some_and(|size| {
            let lagged = std::mem::take(&mut size.holder_lags);
            self.local_geometry || lagged || size.requested != alloc
        });
        let decides = self.local_geometry && window_focused;
        let claim = self.local_layout_geometry || authorized || awaited || follows || decides;
        if claim {
            self.record_claimed(id, alloc, view);
            (SizeIntent::Claim, OpenIntent::LOCAL)
        } else {
            (SizeIntent::Passive, OpenIntent::PASSIVE)
        }
    }

    /// A confirmed creation whose terminal the inventory does not list yet.
    pub(super) fn awaits_creation(&self) -> bool {
        self.pending_effect
            .as_ref()
            .is_some_and(|effect| effect.focus.is_some())
    }

    /// Consumes geometry authorization after a settled draw pass once no
    /// creation focus is still waiting to land.
    /// A pass that showed no terminal, like the first ones of a starting
    /// client, leaves the action for the pass that does.
    pub(super) fn finish_geometry_pass(&mut self, settling: bool, shown: bool) {
        if !settling && !self.awaits_creation() {
            self.local_geometry &= !shown;
            if shown && self.first_use() {
                self.usage = Usage::Used;
            }
            self.local_layout_geometry = false;
        }
    }

    #[cfg(test)]
    pub(super) fn owns(&self, terminal: &str) -> bool {
        self.owned.contains_key(terminal)
    }
}

impl App {
    /// Open intent for an active tiled pane switch.
    pub(super) fn active_open_intent(
        &mut self,
        target: Option<&str>,
        alloc: (u16, u16),
    ) -> OpenIntent {
        self.sizing
            .sync_ownership(&self.pane, &self.size_leases, &self.view);
        self.sizing
            .take_active_open_intent(target, alloc, &self.view)
    }
}
