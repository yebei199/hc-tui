{
  description = "hc-tui built from an upstream release tag, for prebuilt release binaries";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      hc-tui = pkgs.callPackage ./nix/package.nix { };
    in
    {
      packages.${system} = {
        inherit hc-tui;
        default = hc-tui;
        # What the release publishes: the same binary without store paths.
        tarball = pkgs.callPackage ./nix/tarball.nix { inherit hc-tui; };
      };
      apps.${system}.default = {
        type = "app";
        program = "${hc-tui}/bin/hc-tui";
      };
    };
}
