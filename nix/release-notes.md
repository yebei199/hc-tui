hc-tui 0.1.53, built from upstream commit [`03ea83b`](https://github.com/followcat/hc-tui/commit/03ea83ba6b2ed2269ae7b1ba5909f9cd107260c9) (tag `v0.1.53`) plus this fork's changes. They are the patches in [`nix/patches`](https://github.com/yebei199/hc-tui/tree/nix/nix/patches), one per change, and are not in upstream. For what 0.1.53 itself does, see the [upstream release](https://github.com/followcat/hc-tui/releases/tag/v0.1.53).

**Added by this fork**

- `[ui.toast] delivery = "system"` runs `notify-send` (macOS: `terminal-notifier` or AppleScript), and `[ui.sound]` plays `path`, `done_path` and `request_path` with a player found on `PATH`. Without a sound file the bell rings as before.
- `[ui.sidebar.agents] wrap_rows = true` lets a long agent row continue on a second line. Off by default.
- A pane name given by hand is shown even when the program reports its own title.
- `[experimental] reveal_hidden_cursor_for_cjk_ime`, `cjk_ime_agents` and `cjk_ime_cursor_shape` work as in herdr, so an input method's window follows an agent that hides its cursor.
- Plain-text links end at Chinese, Japanese and Korean punctuation.
- A pane keeps up to 320 MB of images instead of 64 MiB, so large screenshots no longer push each other out. Panes that are not on screen share 1 GiB; beyond that the longest hidden pane loses its images.
- Floating panes and popups show images.
- `hc-tui layout` shows and changes workspaces, tabs and splits without opening the UI. See `hc-tui layout --help`.

**Fixed by this fork**

- A tab in which 64 splits had ended on their own could not be split again.
- A floating pane was closed when the first tab or split was made in a workspace started with `hc run`.
- A client could open on the first workspace instead of the one last in focus.

**Install**

- The archive holds `hc-tui`, `LICENSE` and `NOTICE`. The binary is dynamically linked against glibc and libgcc, for x86_64 Linux.
- On NixOS, wrap it with `autoPatchelfHook` and `stdenv.cc.cc.lib`. The recipe is the flake on the `nix` branch.
- Elsewhere, prefer upstream's static musl build: this one needs a glibc as new as nixpkgs' at build time.
- Check where it was built: `gh attestation verify hc-tui-0.1.53-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Known limits and not verified**

- `hc-tui --remote <host> layout …` starts a stopped core on that host.
- After hiding and showing a floating pane, its image returns only when the program draws it again.
- Images in floating panes and the sound players were tested with stand-ins, not on a real kitty window and not by ear. macOS was not tested.
- The test suite was run on the patched source with the same result as on unpatched upstream, but not in this build, which checks only the version output.
- Only tested on NixOS, with herdr-core 0.1.23.
