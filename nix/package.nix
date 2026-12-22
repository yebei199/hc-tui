# Builds the upstream commit named in release.json, not this checkout.
# Patches waiting for upstream go into ./patches and are applied in name order.
{
  lib,
  rustPlatform,
  fetchFromGitHub,
  zig_0_16,
  herdr-core,
  versionCheckHook,
}:
let
  release = lib.importJSON ./release.json;
in
rustPlatform.buildRustPackage {
  pname = "hc-tui";
  inherit (release) version cargoHash;

  src = fetchFromGitHub {
    owner = "followcat";
    repo = "hc-tui";
    inherit (release) rev hash;
    fetchSubmodules = true;
  };
  patches = lib.optionals (builtins.pathExists ./patches) (
    lib.filesystem.listFilesRecursive ./patches
  );

  # vendor/ghostty is the commit nixpkgs' herdr-core vendors too, so its cached
  # Zig dependencies fit. Once they diverge, use zig_0_16.fetchDeps here.
  env.ZIG = lib.getExe zig_0_16;
  # Bundled Zig runtimes overlap with Rust's unwind frames; herdr-core in
  # nixpkgs drops them the same way.
  postPatch = ''
    substituteInPlace vendor/ghostty/src/build/GhosttyLibVt.zig \
      --replace-fail 'lib.bundle_compiler_rt = true;' 'lib.bundle_compiler_rt = false;' \
      --replace-fail 'lib.bundle_ubsan_rt = true;' 'lib.bundle_ubsan_rt = false;'
  '';
  preBuild = ''
    export ZIG_GLOBAL_CACHE_DIR=$(mktemp -d)
    cp -rL ${herdr-core.zigDeps} "$ZIG_GLOBAL_CACHE_DIR/p"
    chmod -R u+w "$ZIG_GLOBAL_CACHE_DIR/p"
  '';

  cargoBuildFlags = [
    "-p"
    "hc-tui"
  ];
  # Upstream's tests need a terminal and a running core.
  doCheck = false;
  doInstallCheck = true;
  nativeInstallCheckInputs = [ versionCheckHook ];
  postInstall = "install -Dm644 LICENSE NOTICE -t $out/share/licenses/hc-tui";

  meta = {
    description = "Terminal UI for herdr-core";
    homepage = "https://github.com/followcat/hc-tui";
    license = lib.licenses.asl20;
    mainProgram = "hc-tui";
    platforms = [ "x86_64-linux" ];
  };
}
