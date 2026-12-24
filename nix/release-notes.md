hc-tui 0.1.56, built from upstream commit [`1dbd08d`](https://github.com/followcat/hc-tui/commit/1dbd08dae0fd1049a1cb7f8caa5206eb3d6c898d) (tag `v0.1.56`) plus this fork's changes. They are the patches in [`nix/patches`](https://github.com/yebei199/hc-tui/tree/nix/nix/patches), one per change, and are not in upstream. For what 0.1.56 itself does, see the [upstream release](https://github.com/followcat/hc-tui/releases/tag/v0.1.56).

**New since `nix-v0.1.56-1`**

- Starting an agent that checks its saved sign-in first, such as Antigravity CLI, no longer rings or shows "needs attention" every time. The sidebar still shows the agent as blocked. A sign-in it asks for later, and any other question or permission prompt, alerts as before. The price: an agent that really is signed out when it starts does not alert either, so look at the sidebar.

**From upstream 0.1.54 to 0.1.56** (already in `nix-v0.1.56-1`)

- An agent that reports an error is shown with its own red `Error` status, ranked right after `Blocked`, instead of `Unknown`.
- "Terminal uses a different size" no longer appears when a program opens or leaves the full screen, when a split ends with `Ctrl+D`, or on a terminal just created.
- Moving down past the end of the agents or spaces list scrolls row by row instead of a page at a time.
- A program in a popup can move the focus to a pane directly, by naming itself in `from` of the `hc-tui-focus` document; the popup closes or hides.
- Command output in the update dialog has one even background.

**Also added by this fork** (already in `nix-v0.1.56-1`)

- The terminal window that has the focus decides how wide its programs are. Focus a window and every pane it shows takes that window's size, without a key or a click. Resizing the focused window or switching its tab does the same. A window without the focus never takes the size back, so "Terminal uses a different size" is left to the windows you are not using. A terminal that never reports its focus behaves as before.
- Drag a workspace row in the expanded sidebar to reorder your workspaces. A repository's checkout takes its linked worktrees along, a workspace stays on its own machine, and every client sees the same order. Releasing beside the sidebar or below the list cancels, as does a dialog or popup opening during the drag.
- Pictures that a program places with kitty's Unicode placeholders, as Claude Code does, are now drawn instead of staying blank. They move with their text, into the scrollback and back, and keep their aspect ratio.
- Set `HC_TUI_RELAUNCH` to the absolute path of the installed command (for example `/etc/profiles/per-user/alice/bin/hc-tui`) and an open client restarts into a newly installed version by itself. It checks every 15 seconds and waits for a quiet moment: no recent input, nothing open or in progress, and the focused pane at its newest line. Programs keep running. Unset, nothing changes.
- `[ui.toast] delivery = "system"` runs `notify-send` (macOS: `terminal-notifier` or AppleScript), and `[ui.sound]` plays `path`, `done_path` and `request_path` with a player found on `PATH`. Without a sound file the bell rings as before.
- `[ui.sidebar.agents] wrap_rows = true` lets a long agent row continue on a second line. Off by default.
- A pane name given by hand is shown even when the program reports its own title.
- `[experimental] reveal_hidden_cursor_for_cjk_ime`, `cjk_ime_agents` and `cjk_ime_cursor_shape` work as in herdr, so an input method's window follows an agent that hides its cursor.
- Plain-text links end at Chinese, Japanese and Korean punctuation.
- A pane keeps up to 320 MB of images instead of 64 MiB, so large screenshots no longer push each other out. Panes that are not on screen share 1 GiB; beyond that the longest hidden pane loses its images.
- Floating panes and popups show images.
- `hc-tui layout` shows and changes workspaces, tabs and splits without opening the UI. See `hc-tui layout --help`.

**Fixed by this fork** (already in `nix-v0.1.56-1`)

- A window that opens narrow and is widened a moment later, as tiling window managers do, no longer leaves its programs narrow until the first key. When the client that sets the size closes, the programs take the real width of the window that remains, not the width it had when it opened.
- Dragging a workspace no longer loses or misplaces rows. A row lands only in its own machine's part of the list, and the end of a list is always reachable. When another client changes the order at the same moment, its workspaces keep their place. Numbers, the navigator, the agents panel and next/previous workspace follow the rows for a repository's worktrees too. The drag also ends when the window loses focus or changes size, when you fold the sidebar, and when a popup is starting.
- A tab in which 64 splits had ended on their own could not be split again.
- A floating pane was closed when the first tab or split was made in a workspace started with `hc run`.
- A client could open on the first workspace instead of the one last in focus.

**Install**

- The archive holds `hc-tui`, `LICENSE` and `NOTICE`. The binary is dynamically linked against glibc and libgcc, for x86_64 Linux.
- On NixOS, wrap it with `autoPatchelfHook` and `stdenv.cc.cc.lib`. The recipe is the flake on the `nix` branch.
- Elsewhere, prefer upstream's static musl build: this one needs a glibc as new as nixpkgs' at build time.
- Check where it was built: `gh attestation verify hc-tui-0.1.56-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Known limits and not verified**

- An agent that starts signed out is shown as blocked in the sidebar, without a sound or a notification.
- kitty reports only changes of the focus, not the focus a window already has. A kitty window that opens while another client uses the same terminal takes the size at its first key or click, or when it gets the focus again. The same holds for a window that kept the focus on one computer while you worked on another.
- Popups and floating panes keep their old rule: they take the size when they open and when you type in them.
- The size changes were tested with real clients on herdr-core 0.1.23 whose window size and focus reports came from a script, not with two real computers.
- Pictures drawn before a relaunch are gone until the program draws them again.
- A Unicode placeholder picture is centred only to the nearest cell edge on its short side, so it can sit up to half a cell off centre.
- A pane shows at most 512 pieces of placeholder pictures. A picture is one piece, or one per row where text cuts it.
- With several virtual placements of one image, a cell that names none may pick a different one than kitty would.
- Placeholder pictures and the relaunch were tested with a terminal emulator standing in for the host, and with a recording of Claude Code's output; not on a real kitty or Ghostty window, and not with a live Claude Code session.
- `--remote` relaunch was tried with a stand-in `ssh`, not against a real ssh remote. A relaunch through a real Nix profile link was not tried.
- `hc-tui --remote <host> layout …` starts a stopped core on that host.
- After hiding and showing a floating pane, its image returns only when the program draws it again.
- Images in floating panes and the sound players were tested with stand-ins, not on a real kitty window and not by ear. macOS was not tested.
- The test suite passes on the patched source, but it is not run in this build, which checks only the version output.
- Only tested on NixOS, with herdr-core 0.1.23.
