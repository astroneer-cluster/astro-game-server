{
  description = "Rust ASTRONEER dedicated server launcher for Linux";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { nixpkgs, flake-utils, ... }:
    flake-utils.lib.eachSystem [ "x86_64-linux" ] (system:
      let
        pkgs = import nixpkgs { inherit system; };
        launcher = pkgs.rustPlatform.buildRustPackage {
          pname = "astro-game-server";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml ./Cargo.lock ./src ./examples ./tests ./LICENSE
            ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.makeWrapper ];
          # The TLS test peer uses rustls with Nixpkgs' system AWS-LC.
          nativeCheckInputs = [ pkgs.pkg-config ];
          checkInputs = [ pkgs.aws-lc ];
          # CLI process fixtures use Linux FHS paths and run in native CI.
          cargoTestFlags = [ "--lib" "--test" "preflight" ];
          postInstall = ''
            makeWrapper "$out/bin/astro-game-launcher" "$out/bin/AstroTuxLauncher" \
              --run 'mkdir -p "''${XDG_DATA_HOME:-$HOME/.local/share}/AstroTuxLauncher"' \
              --run 'cd "''${XDG_DATA_HOME:-$HOME/.local/share}/AstroTuxLauncher"' \
              --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.wineWow64Packages.staging pkgs.gnutls ]} \
              --add-flags "serve -d ${pkgs.depotdownloader}/bin/DepotDownloader"
          '';
          meta = {
            description = "ASTRONEER game launcher for Wine";
            license = pkgs.lib.licenses.gpl3Only;
            mainProgram = "AstroTuxLauncher";
          };
        };
      in {
        packages.default = launcher;
        packages.AstroTuxLauncher = launcher;
      });
}
