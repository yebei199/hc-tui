hc-tui 0.1.51, built unmodified from upstream commit [`c29178a`](https://github.com/followcat/hc-tui/commit/c29178a60c2d1e18f7ea836e950819f526117dac) (tag `v0.1.51`). This fork only adds the Nix build; for what the version does, see the [upstream release](https://github.com/followcat/hc-tui/releases/tag/v0.1.51).

**Install**

- The archive holds `hc-tui`, `LICENSE` and `NOTICE`. The binary is dynamically linked against glibc and libgcc, for x86_64 Linux.
- On NixOS, wrap it with `autoPatchelfHook` and `stdenv.cc.cc.lib`. The recipe is the flake on the `nix` branch.
- Elsewhere, prefer upstream's static musl build: this one needs a glibc as new as nixpkgs' at build time.
- Check where it was built: `gh attestation verify hc-tui-0.1.51-x86_64-linux-gnu.tar.gz --repo yebei199/hc-tui`.

**Not verified**

- Upstream's test suite is not run in this build. Only the version output is checked.
- Only tested on NixOS, with herdr-core 0.1.23.
