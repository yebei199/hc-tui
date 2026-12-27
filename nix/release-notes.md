hc-tui 0.1.59, built from upstream commit [`a98a2d6`](https://github.com/followcat/hc-tui/commit/a98a2d6e06f075ba9eae4ffc8b6e94b0eb30e814) (tag `v0.1.59`) plus this fork's changes. They are the patches in [`nix/patches`](https://github.com/yebei199/hc-tui/tree/nix/nix/patches), one per change, and are not in upstream.

**Changed since `nix-v0.1.59-1`**

- A window you just opened no longer takes the size of the terminals it shows, whether or not other windows are open. It takes over when you first type, click, scroll or resize it, and then gives every pane in view its size at that moment. Before, a window that opened narrow and was widened right after gave each program two sizes, and a busy full-screen program such as Claude Code could stay cut off on the right.
- So a new window you leave alone shows the programs at the width of the last window, even when it is the only one. Click it, type or resize it to change that. Coming back to it does not count as use before that.
- Until the first use, pointer movement, lock keys and media keys are not passed to the programs.
- Leaving a pane while a key is down no longer turns grapheme clusters (mode 2027) back on for the old connection of a program that had turned them off.

**Fixed since `nix-v0.1.57-1`**

- Pictures no longer disappear when you leave a pane after typing in it and come back. Typing Chinese, Japanese or Korean once was enough to lose them, and so was leaving while a key was still down.
- Each time you left a pane after typing Chinese, Japanese or Korean text in it, its old connection could stay open and answer the program's queries a second time. Such text no longer counts as a key held down.

**New from upstream 0.1.58 and 0.1.59**

- When the program in the focused pane uses the mouse, a `MOUSE` badge appears at the right of the tab bar, and on the borders of splits and popups. Click it, press `Ctrl+B M` (`[keys] toggle_mouse_tracking`) or use the pane's right-click menu to keep the mouse for hc-tui in that pane: dragging selects text and the wheel scrolls back. The same again gives the mouse back to the program.
- `[ui] show_terminal_id = true` shows the `hc` address of each pane (`t1`) in tabs and on pane borders. Off by default ([#185](https://github.com/followcat/hc-tui/pull/185)).
- A link a program left open no longer spreads over the whole screen after a tab switch or a soft reset, and kitty no longer highlights unrelated places together when you point at a link.
- Upstream now has its own Nix flake, which builds from source without this fork's changes ([#184](https://github.com/followcat/hc-tui/pull/184)).
- The built-in agent skill (`hc-tui --skill`) explains where to open another agent. In this build it also covers `hc-tui layout`.

No setting was renamed or removed since `nix-v0.1.57-1`. See the upstream releases [0.1.58](https://github.com/followcat/hc-tui/releases/tag/v0.1.58) and [0.1.59](https://github.com/followcat/hc-tui/releases/tag/v0.1.59) for the rest.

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
- Check where it was built: `gh attestation verify hc-tui-0.1.59-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Known limits and not verified**

- kitty reports only changes of the focus, not the focus a window already has. A window in use that kept the focus on one computer while you worked on another, or that restarted while focused, takes the size at its next key or click, or when it gets the focus again.
- If a window got its final size before hc-tui started in it, there is no resize to notice: type, click or scroll to take over.
- Two real size changes in a window already in use still reach its programs as two. A full-screen program that is busy through both can stay cut off until it repaints.
- On a core that takes more than 50 ms to send the layout, a new window shows the first tab before the one last in focus; used that early, it takes the size of that first tab only.
- Popups and floating panes keep their old rule: they take the size when they open and when you type in them. Floating panes a new window finds already running wait for its first use.
- The size rules were tried with real clients on herdr-core 0.1.23-1, 0.1.23-2 and 0.1.23-3, with window sizes and focus reports coming from a script, not on two real computers. The restart was tried with `HC_TUI_RELAUNCH`, not with the restart button.
- Pictures drawn before a relaunch are gone until the program draws them again.
- A picture still being sent at the moment you leave a pane with a key down is lost.
- Narrow text from an input method, such as “ or …, can still keep an old connection open after you leave the pane, unless the program asks for every key as an escape code. The pictures stay.
- The relaunch was tested with a terminal emulator standing in for the host, not on a real kitty or Ghostty window. `--remote` relaunch was tried with a stand-in `ssh`. A relaunch through a real Nix profile link was not tried.
- `hc-tui --remote <host> layout …` starts a stopped core on that host.
- After hiding and showing a floating pane, its image returns only when the program draws it again.
- Images in floating panes and the sound players were tested with stand-ins, not on a real kitty window and not by ear. macOS was not tested.
- The test suite is not run in this build, which checks only the version output. On NixOS, `cargo test` passes on the patched source; the tests that need a real core, sshd or agent are skipped there.
- Only tested on NixOS.
