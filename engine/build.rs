//! Puts the text detector that `jobs::credits` embeds (PP-OCRv6, small) in `OUT_DIR`. It is
//! downloaded from the URL pinned in `models/text_det.json`, unless `TEXT_DET_MODEL` names a local
//! copy: a Nix build has no network, and `nix/packages/engine.nix` fetches the same pin itself.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use sha2::{Digest, Sha256};

const PIN: &str = "models/text_det.json";
const LOCAL: &str = "TEXT_DET_MODEL";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={PIN}");
    println!("cargo:rerun-if-env-changed={LOCAL}");

    let pin: serde_json::Value =
        serde_json::from_slice(&fs::read(PIN).expect(PIN)).expect("the pin is JSON");
    let field = |name: &str| {
        pin[name]
            .as_str()
            .unwrap_or_else(|| panic!("{PIN}: no {name}"))
    };
    let (url, sha256) = (field("url"), field("sha256"));

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let (model, origin) = match env::var(LOCAL) {
        Ok(path) => {
            println!("cargo:rerun-if-changed={path}");
            (read(Path::new(&path)), path)
        }
        Err(_) => (download(url, &out.join("download")), url.to_owned()),
    };

    let got = hex::encode(Sha256::digest(&model));
    assert!(
        got == sha256,
        "{origin} has sha256 {got}, {PIN} wants {sha256}"
    );
    fs::write(out.join("text_det.onnx"), model).expect("write the model to OUT_DIR");
}

fn download(url: &str, to: &Path) -> Vec<u8> {
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "--max-time", "60", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .unwrap_or_else(|e| {
            panic!("cannot run curl ({e}): install it, or set {LOCAL} to a copy of {url}")
        });
    assert!(
        status.success(),
        "curl could not fetch {url} ({status}): offline, set {LOCAL} to a copy of it"
    );
    read(to)
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}
