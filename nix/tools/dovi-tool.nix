{
  lib,
  dovi-tool,
  fetchFromGitHub,
}:
# Same contract as nix/tools/node.nix, with deploy/engine.Dockerfile's
# DOVI_TOOL_VERSION as the declaration (renovate bumps it from upstream's
# tags): the engine image and the flake run one dovi_tool. When nixpkgs ships
# another version its recipe is rebuilt from the declared tag, on the source and
# cargo vendor hashes `.github/workflows/renovate-pins.yaml` keeps in
# toolchains.json.
let
  declared = lib.head (
    lib.elemAt (builtins.split "\nARG DOVI_TOOL_VERSION=([0-9.]+)\n" (builtins.readFile ../../deploy/engine.Dockerfile)) 1
  );

  hashes =
    (lib.importJSON ../toolchains.json).dovi_tool.${declared} or (throw ''
      deploy/engine.Dockerfile declares dovi_tool ${declared}, but the locked nixpkgs has ${dovi-tool.version},
      and nix/toolchains.json has no hashes for ${declared}.
      Add {"src", "cargo"} under "dovi_tool": the source's with
      `nix store prefetch-file --unpack https://github.com/quietvoid/dovi_tool/archive/refs/tags/${declared}.tar.gz`,
      the cargo vendor's from the mismatch a build against lib.fakeHash reports.
    '');
in
if dovi-tool.version == declared then
  dovi-tool
else
  dovi-tool.overrideAttrs {
    version = declared;
    src = fetchFromGitHub {
      owner = "quietvoid";
      repo = "dovi_tool";
      tag = declared;
      hash = hashes.src;
    };
    cargoHash = hashes.cargo;
  }
