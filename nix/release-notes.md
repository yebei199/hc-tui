hc-tui 0.1.67, built from upstream commit [`385bb43`](https://github.com/followcat/hc-tui/commit/385bb431131130d643efd4ec3a79a95132b46823) (tag `v0.1.67`) plus this fork's changes. They are the patches in [`nix/patches`](https://github.com/yebei199/hc-tui/tree/nix/nix/patches), one per change, and are not in upstream.

**Changed since `nix-v0.1.59-2`**

- The base moved from upstream 0.1.59 to 0.1.67. The fork's size rules, drag order, alerts, relaunch and `hc-tui layout` behave as before, adapted to upstream's reworked code.
- Four of the fork's patches are gone because upstream took them: pictures survive leaving a pane ([#189](https://github.com/followcat/hc-tui/pull/189)) and text from an input method is no held key ([#190](https://github.com/followcat/hc-tui/pull/190)).

**New from upstream 0.1.60 to 0.1.67**

- `Ctrl+B e` (`[keys] edit_scrollback`) opens the last 1 MiB of the focused pane in `$VISUAL` or `$EDITOR`, in a popup on the pane's machine.
- Quick Preview plays more audio formats (M4A, AAC, AIFF, CAF and others) and shows more image formats.
- `Ctrl+Click` follows a path or URL that a program broke across lines, and one wrapped in a tool call such as `Read(~/a.png)`.
- New settings, all off or unchanged by default: `[keys] toggle_split_direction` turns a split between side by side and stacked, `[ui] tab_status_indicators` puts agent status icons in tab titles, `[ui] open_no_parent_workers_as_popup` opens agents without a parent in a popup, and `zoom = false` on a `type = "pane"` command opens a plain split.
- The Machines popup manages Herdr Network peers on a core that offers them.
- Terminal output is written by its own thread, so a stalled terminal no longer blocks the client, and a fast unbracketed paste is no longer cut off with "Pending terminal input exceeded the bounded queue". After a resize or a focus gain the client sets its keyboard, mouse and focus modes on the terminal again.
- Many fixes around closing workspaces on the wrong machine, stale clicks after a resize, slow operations blocking others and Kitty uploads over the size limit.
- The built-in agent skill (`hc-tui --skill`) says more about working with agents in other tabs, workspaces and machines.

No setting was renamed or removed. See the upstream [CHANGELOG](https://github.com/followcat/hc-tui/blob/v0.1.67/CHANGELOG.md) for the rest.

**Before you upgrade**

Use it with a core that negotiates `size_control`: [herdr-core `nix-v0.1.23-2`](https://github.com/yebei199/herdr-core/releases/tag/nix-v0.1.23-2) or later, or any core after 0.1.23 that has it. On official herdr-core 0.1.23 or older, as with upstream's own client, a window that is not setting the size keeps the core at the width it last asked for, so when the window that set the size closes, the programs can fall back to that old width.

With `size_control`, the core knows an idle window's size at once, but it does not hand the size to anyone by itself: when the window that set it closes and another remains, the programs keep the old size until you type, click or focus a window.

Coming from a release before `nix-v0.1.57-1`, read [its notes](https://github.com/yebei199/hc-tui/releases/tag/nix-v0.1.57-1) too: that version moved the keyboard lock key and removed some `[ui]` settings. It also let a window you open take the size at once, which this release undoes.

**Also added by this fork**

- The terminal window that has the focus decides how wide its programs are. Focus a window and every pane it shows takes that window's size, without a key or a click. Resizing the focused window or switching its tab does the same. A window without the focus never takes the size back. A window you just opened waits for its first use, as described above.
- Set `HC_TUI_RELAUNCH` to the absolute path of the installed command (for example `/etc/profiles/per-user/alice/bin/hc-tui`) and an open client restarts into a newly installed version by itself. It checks every 15 seconds and waits for a quiet moment. Programs keep running. Unset, nothing changes.
- `[ui.toast] delivery = "system"` runs `notify-send` (macOS: `terminal-notifier` or AppleScript), and `[ui.sound]` plays `path`, `done_path` and `request_path` with a player found on `PATH`. Without a sound file the bell rings as before.
- `[ui.sidebar.agents] wrap_rows = true` lets a long agent row continue on a second line. Off by default.
- A pane name given by hand is shown even when the program reports its own title.
- `[experimental] reveal_hidden_cursor_for_cjk_ime`, `cjk_ime_agents` and `cjk_ime_cursor_shape` work as in herdr, so an input method's window follows an agent that hides its cursor.
- Plain-text links end at Chinese, Japanese and Korean punctuation.
- A pane keeps up to 320 MB of images instead of 64 MiB. Panes that are not on screen share 1 GiB.
- Floating panes and popups show images.
- `hc-tui layout` shows and changes workspaces, tabs and splits without opening the UI. See `hc-tui layout --help`.

**Fixed by this fork**

- A terminal this client sizes follows its pane when another client, `hc-tui layout` or an ending neighbor changes the layout.
- A tab in which 64 splits had ended on their own could not be split again.
- A floating pane was closed when the first tab or split was made in a workspace started with `hc run`.
- A client could open on the first workspace instead of the one last in focus.

**Install**

- The archive holds `hc-tui`, `LICENSE` and `NOTICE`. The binary is dynamically linked against glibc and libgcc, for x86_64 Linux.
- On NixOS, wrap it with `autoPatchelfHook` and `stdenv.cc.cc.lib`. The recipe is the flake on the `nix` branch.
- Elsewhere, prefer upstream's static musl build: this one needs a glibc as new as nixpkgs' at build time.
- Check where it was built: `gh attestation verify hc-tui-0.1.67-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Known limits and not verified**

- kitty reports only changes of the focus, not the focus a window already has. A window in use that kept the focus on one computer while you worked on another, or that restarted while focused, takes the size at its next key or click, or when it gets the focus again.
- If a window got its final size before hc-tui started in it, there is no resize to notice: type, click or scroll to take over.
- Two real size changes in a window already in use still reach its programs as two. A full-screen program that is busy through both can stay cut off until it repaints.
- On a core that takes more than 50 ms to send the layout, a new window shows the first tab before the one last in focus; used that early, it takes the size of that first tab only.
- Popups and floating panes keep their old rule: they take the size when they open and when you type in them. Floating panes a new window finds already running wait for its first use.
- The size rules were tried with real clients on herdr-core 0.1.23-1 to 0.1.23-3 with the 0.1.59 base, with window sizes and focus reports coming from a script, not on two real computers. On the 0.1.67 base they were run only through the fork's tests, as was the restart.
- Pictures drawn before a relaunch are gone until the program draws them again.
- A picture still being sent at the moment you leave a pane with a key down is lost.
- `hc-tui layout` ignores `[ui] open_no_parent_workers_as_popup` and treats an agent without a parent as a pane.
- Narrow text from an input method, such as “ or …, can still keep an old connection open after you leave the pane, unless the program asks for every key as an escape code. The pictures stay.
- The relaunch was tested with a terminal emulator standing in for the host, not on a real kitty or Ghostty window. `--remote` relaunch was tried with a stand-in `ssh`. A relaunch through a real Nix profile link was not tried.
- `hc-tui --remote <host> layout …` starts a stopped core on that host.
- After hiding and showing a floating pane, its image returns only when the program draws it again.
- Images in floating panes and the sound players were tested with stand-ins, not on a real kitty window and not by ear. macOS was not tested.
- The test suite is not run in this build, which checks only the version output. For this release only the tests that the patches add or change were run on NixOS, not the whole suite; they pass, and the one that needs a real core was skipped.
- Only tested on NixOS.
