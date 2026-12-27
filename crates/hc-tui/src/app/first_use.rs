//! The first use of a window a person just opened.
use hc_vt::{Action, Key};

use super::input::MouseEventKind;
use super::{App, UiEvent};

/// What an event means to a window nobody used yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FirstUse {
    /// Somebody types, clicks, scrolls or resizes the window.
    Yes,
    /// No use, and the program must not get it: any input makes the core apply
    /// this window's size.
    Ignore,
    No,
}

/// The kitty codes of the lock keys, and of the media and volume keys.
fn is_lock_or_media(key: Key) -> bool {
    matches!(key, Key::Functional(57358..=57360 | 57428..=57440))
}

/// `area` is the size of the window before the event. kitty reports the focus
/// only when it changes, so a resize counts unless the focus was lost.
fn first_use_of(event: &UiEvent, area: (u16, u16), focused: Option<bool>) -> FirstUse {
    match event {
        // Lock and media keys arrive while the user drives the compositor, and
        // a release can belong to the key that opened the window.
        UiEvent::Key(key)
            if key.input.action == Action::Release || is_lock_or_media(key.input.key) =>
        {
            FirstUse::Ignore
        }
        UiEvent::Key(_) | UiEvent::Text(_) | UiEvent::Paste(_) => FirstUse::Yes,
        UiEvent::Mouse(mouse) => match mouse.kind {
            MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_) => {
                FirstUse::Ignore
            }
            _ => FirstUse::Yes,
        },
        UiEvent::Resize { cols, rows } if (*cols, *rows) != area && focused != Some(false) => {
            FirstUse::Yes
        }
        _ => FirstUse::No,
    }
}

impl App {
    /// Whether the event goes on. Only a window nobody used yet holds one back.
    pub(super) fn admit_input(&mut self, event: &UiEvent) -> bool {
        if !self.sizing.untouched() {
            return true;
        }
        match first_use_of(event, self.area, self.outer_focused) {
            FirstUse::Yes => self.use_window(event),
            FirstUse::Ignore => return false,
            FirstUse::No => {}
        }
        true
    }

    /// A frame can see the new size of the window before its event comes, which
    /// then changes nothing any more.
    pub(super) fn notice_resize(&mut self, cols: u16, rows: u16) {
        let event = UiEvent::Resize { cols, rows };
        if self.sizing.untouched()
            && first_use_of(&event, self.area, self.outer_focused) == FirstUse::Yes
        {
            self.use_window(&event);
        }
    }

    /// Takes over the size of everything shown before the event goes on, so no
    /// input reaches a program ahead of it. What cannot be sized yet is claimed
    /// by the frame that can, and typed input waits for that.
    fn use_window(&mut self, event: &UiEvent) {
        let mut resized = None;
        if let UiEvent::Resize { cols, rows } = event {
            self.area = (*cols, *rows);
            resized = Some(self.area);
        }
        self.sizing.use_window(resized);
        self.pane.hold_input(true);
        self.sync_tiled_geometry(self.area.0, self.area.1);
    }
}
