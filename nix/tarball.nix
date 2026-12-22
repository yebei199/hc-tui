# The binary keeps no path into /nix/store: a generic loader and no rpath.
# Install it with autoPatchelfHook on NixOS.
{
  runCommand,
  patchelf,
  nukeReferences,
  hc-tui,
}:
runCommand "hc-tui-${hc-tui.version}-x86_64-linux-gnu.tar.gz"
  {
    nativeBuildInputs = [
      patchelf
      nukeReferences
    ];
  }
  ''
    mkdir stage
    install -m755 ${hc-tui}/bin/hc-tui stage/hc-tui
    install -m644 ${hc-tui}/share/licenses/hc-tui/* stage/
    patchelf --set-interpreter /lib64/ld-linux-x86-64.so.2 --remove-rpath stage/hc-tui
    # patchelf leaves the old strings behind as dead bytes; blank their hashes.
    nuke-refs stage/hc-tui
    if grep -a -o '/nix/store/[a-z0-9]\{32\}-[A-Za-z0-9.+_-]*' stage/hc-tui | grep -v '/nix/store/e\{32\}-'; then
      echo "the binary still names store paths" >&2
      exit 1
    fi
    tar --sort=name --mtime=@1 --owner=0 --group=0 --numeric-owner -C stage -cf - . | gzip -n > $out
  ''
