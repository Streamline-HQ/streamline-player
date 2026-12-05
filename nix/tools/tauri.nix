{
  cargo-tauri,
  fetchFromGitHub,
}:
# nixpkgs ships the Tauri 2 CLI; the app is on the Tauri 3 alpha, whose CLI
# is the one that knows a custom runtime from wry when it bundles. The version
# is src-tauri/Cargo.toml's `tauri`, and release.yaml's TAURI_CLI_VERSION.
# Drop this file for nixpkgs' cargo-tauri once it carries Tauri 3.
cargo-tauri.overrideAttrs (
  finalAttrs: _prev: {
    version = "3.0.0-alpha.6";
    src = fetchFromGitHub {
      owner = "tauri-apps";
      repo = "tauri";
      tag = "tauri-cli-v${finalAttrs.version}";
      hash = "sha256-KXzZJkhLew1YrOUyd4POm7+beX3nwIMvd4oTXaLAti0=";
    };
    cargoHash = "sha256-w9DwWeaR3rLZQHz/3sH/BEY3vbTjmDcIUNFPdHP35WE=";
    # nixpkgs' only patch is for the macOS bundler and is cut against Tauri 2.
    patches = [ ];
  }
)
