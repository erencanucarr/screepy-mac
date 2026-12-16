{
  description = "Screenshot, screen recording, OCR and QR tool for macOS (port of screepy)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
  inputs.rust-overlay.url = "github:oxalica/rust-overlay";
  inputs.rust-overlay.inputs.nixpkgs.follows = "nixpkgs";

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAll =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
    in
    {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            clippy
            rustfmt
            rust-analyzer
          ];
        };

        cross = pkgs.mkShell {
          packages = [
            (pkgs.rust-bin.stable.latest.minimal.override {
              extensions = [ "clippy" ];
              targets = [ "aarch64-apple-darwin" ];
            })
          ];
        };
      });
    };
}
