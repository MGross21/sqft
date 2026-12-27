{
  description = "Arrange the furniture you own in the apartment you want";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, rust-overlay, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (s: f (nixpkgs.legacyPackages.${s}.extend rust-overlay.overlays.default));
    in
    {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            binaryen
            ffmpeg
            just
            lld
            rust-analyzer
            (rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
            trunk
            uv
            wasm-bindgen-cli
          ] ++ lib.optionals stdenv.hostPlatform.isLinux [ chromium ];
        };
      });
    };
}
