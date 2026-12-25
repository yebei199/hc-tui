hc-tui 0.1.57, built from upstream commit [`fc8e727`](https://github.com/followcat/hc-tui/commit/fc8e7279e1889202052bec4a5d935dd955b64d46) (tag `v0.1.57`) plus this fork's changes. They are the patches in [`nix/patches`](https://github.com/yebei199/hc-tui/tree/nix/nix/patches), one per change, and are not in upstream.

**Before you upgrade**

**A window you open now takes the size**, also from a window on another computer, without a key: it counts as focused when it first shows its terminals. A window that restarted itself after an update, or reconnected, does not.

**This one upgrade can move sizes once.** A client of an earlier release that restarts itself into this one (`HC_TUI_RELAUNCH` or the restart button) cannot say that it restarted, so it counts as newly opened and takes the size of what it shows, even when it sits idle on another computer. Type in or focus the window you work in to take it back. Later updates do not do this.

This release also drops the fork's workaround that kept the size of an idle window current on cores without `size_control`. Use it with a core that negotiates `size_control`: [herdr-core `nix-v0.1.23-2`](https://github.com/yebei199/herdr-core/releases/tag/nix-v0.1.23-2), or any core after 0.1.23 that has it. On official herdr-core 0.1.23 or older, as with upstream's own client, a window that is not setting the size (one that restarted, or lost the size to another) keeps the core at the width it last asked for, so when the window that set the size closes, the programs can fall back to that old width.

With `size_control`, the core knows an idle window's size at once, but it does not hand the size to anyone by itself: when the window that set it closes and another remains, the programs keep the old size until you type, click or focus a window.

**Now part of upstream 0.1.57**

Dragging workspaces ([#180](https://github.com/followcat/hc-tui/pull/180)), pictures placed with kitty's Unicode placeholders ([#177](https://github.com/followcat/hc-tui/pull/177)) and no alert for an agent's startup sign-in check ([#181](https://github.com/followcat/hc-tui/pull/181)) were this fork's changes and now come from upstream.

**New from upstream 0.1.57**

- The keyboard lock moved from `Ctrl+G` to `Ctrl+B Ctrl+G`, so programs receive `Ctrl+G`. `[keys] toggle_lock = "ctrl+g"` restores the old key ([#179](https://github.com/followcat/hc-tui/pull/179)).
- These `[ui]` settings are gone and their behavior is always on: `agent_panel_space_headers`, `agent_row_status_message`, `fold_worker_helpers`, `nest_worker_terminals`, `pinned_agents`, `popup_backdrop`, `popup_shadow`. If you had turned one off, it now applies anyway.
- `--remote ssh+docker://…` connects to an `hc` session inside a Docker container on an SSH host ([#175](https://github.com/followcat/hc-tui/pull/175)).

See the [upstream release](https://github.com/followcat/hc-tui/releases/tag/v0.1.57) for the rest.

**Also added by this fork**

- The terminal window that has the focus decides how wide its programs are. Focus a window and every pane it shows takes that window's size, without a key or a click. Resizing the focused window or switching its tab does the same. A window without the focus never takes the size back. A window you just opened counts as focused once, also in a terminal that reports no focus when it opens, such as kitty.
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
- Check where it was built: `gh attestation verify hc-tui-0.1.57-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Known limits and not verified**

- kitty reports only changes of the focus, not the focus a window already has. A window that kept the focus on one computer while you worked on another, or that restarted while focused, takes the size at its next key or click, or when it gets the focus again.
- A window you open counts as focused even if you have already switched elsewhere and the terminal never says so.
- On a core that takes more than 50 ms to send the layout, a new window shows the first tab before the one last in focus; it takes the size of that first tab only.
- Popups and floating panes keep their old rule: they take the size when they open and when you type in them.
- The size rules were tried with real clients on herdr-core 0.1.23-1 and 0.1.23-2, with window sizes and focus reports coming from a script, not on two real computers. The restart was tried with `HC_TUI_RELAUNCH`, not with the restart button.
- Pictures drawn before a relaunch are gone until the program draws them again.
- The relaunch was tested with a terminal emulator standing in for the host, not on a real kitty or Ghostty window. `--remote` relaunch was tried with a stand-in `ssh`. A relaunch through a real Nix profile link was not tried.
- `hc-tui --remote <host> layout …` starts a stopped core on that host.
- After hiding and showing a floating pane, its image returns only when the program draws it again.
- Images in floating panes and the sound players were tested with stand-ins, not on a real kitty window and not by ear. macOS was not tested.
- The test suite is not run in this build, which checks only the version output. On NixOS, 12 tests that need commands in `/usr/bin` fail on the patched source as they do on upstream's; the rest pass.
- Only tested on NixOS.
