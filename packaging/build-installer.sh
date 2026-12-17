#!/usr/bin/env bash
# Build one unsigned desktop installer (plan D7, O11): `nsis` on Windows, `deb` on
# Ubuntu 22.04. Needs: python3 >= 3.11, pnpm, `cargo-about`, `cargo-tauri` 2.x, and on
# Linux the webkit2gtk 4.1 build dependencies (apps/mochi-desktop/README.md).
# Output: target/release/bundle/<nsis|deb>/ and target/packaging/THIRD-PARTY-LICENSES.txt
#
# Windows code signing is NOT done (owner decision 2026-10-14: no Authenticode for 1.0).
# Updater artifacts (a `.sig` next to each installer, signed with the owner's minisign key)
# are made only when MOCHI_UPDATER_ARTIFACTS=1, which the release workflow sets; then
# TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD must be set (the script
# stops with a clear message if they are not). An ordinary build, and every PR build,
# needs no key and reads none.
set -euo pipefail

kind="${1:?usage: build-installer.sh nsis|deb}"
case "$kind" in nsis | deb) ;; *) echo "unknown bundle '$kind' (nsis|deb only: O11)" >&2; exit 2 ;; esac

if [ "${MOCHI_UPDATER_ARTIFACTS:-0}" = 1 ]; then
  : "${TAURI_SIGNING_PRIVATE_KEY:?MOCHI_UPDATER_ARTIFACTS=1 needs TAURI_SIGNING_PRIVATE_KEY (the updater signing key; docs/dev/packaging.md)}"
  : "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:?MOCHI_UPDATER_ARTIFACTS=1 needs TAURI_SIGNING_PRIVATE_KEY_PASSWORD}"
fi

cd "$(dirname "$0")/.."
licenses=target/packaging/THIRD-PARTY-LICENSES.txt

# 1. The full third-party license list; fails on a license outside packaging/about.toml.
# pnpm runs inside the UI directory: corepack takes the version from the nearest
# package.json's `packageManager`, and the repository root has none.
(cd apps/mochi-desktop/ui && pnpm install --frozen-lockfile)
python3 packaging/licenses.py "$licenses"

# 2. The UI that the release binary embeds (build.frontendDist).
(cd apps/mochi-desktop/ui && pnpm build)

# 3. The foreign-format helper (plan D8, T16): the isolated process that parses ZIP, 7z,
# RAR and tar (`engine` feature, release profile). Tauri's `bundle.externalBin` takes it
# as binaries/<name>-<target triple>[.exe] and installs it, without the suffix, next to
# the app (NSIS: the install directory; deb: /usr/bin), which is where the app looks
# (mochi_foreign::default_helper_path). It is in the overlay below, not in
# tauri.conf.json, so that a plain `cargo build`/`cargo test` of the app needs no helper.
triple=$(rustc -vV | sed -n 's/^host: //p')
case "$triple" in
  x86_64-pc-windows-msvc) ext=.exe ;;
  x86_64-unknown-linux-gnu) ext= ;;
  *) echo "unsupported build host '$triple' (O11: Windows and Ubuntu x86-64 only)" >&2; exit 2 ;;
esac
cargo build --release --locked -p mochi-foreign --features engine --bin mochi-foreign-helper
mkdir -p apps/mochi-desktop/src-tauri/binaries
cp "target/release/mochi-foreign-helper$ext" "apps/mochi-desktop/src-tauri/binaries/mochi-foreign-helper-$triple$ext"

# 3a. The `mochi` command-line program (crates/mochi-cli), so that an installed MOCHI can
# also be scripted. NSIS: <install dir>\bin\mochi.exe, a folder holding only it, which
# packaging/nsis/hooks.nsh adds to the user's PATH (the install directory itself also holds
# uninstall.exe, which must not be on PATH). deb: /usr/bin/mochi, through externalBin.
cargo build --release --locked -p mochi-cli --bin mochi
if [ "$kind" = deb ]; then
  cp target/release/mochi "apps/mochi-desktop/src-tauri/binaries/mochi-$triple"
fi

# 3b. Windows only: the Explorer context-menu handler (crates/mochi-shellext, a classic
# IContextMenu COM DLL; owner decision 2026-10-20, O10). The overlay below installs it as
# mochi-shellext-<app version>.dll next to the app: a VERSIONED name, because Explorer keeps
# a loaded shell extension locked and an update must not need to overwrite it
# (packaging/nsis/hooks.nsh registers exactly that name).
if [ "$kind" = nsis ]; then
  cargo build --release --locked -p mochi-shellext
  test -f target/release/mochi_shellext.dll
fi

# 3c'. Windows only: the signed sparse package that puts the same DLL's entries at the top
# level of the Windows 11 Explorer menu (owner decision 2026-12-17, O10 amendment;
# packaging/msix/). Built only when MOCHI_MENU_CERT_PFX and MOCHI_MENU_CERT_PASSWORD are
# set (the release workflow, and the CI rehearsal with a throwaway certificate); without
# them the installer simply has no package and the menu stays under "Show more options".
menu=target/packaging/menu
rm -rf "$menu"
if [ "$kind" = nsis ]; then
  menu_version=$(python3 -I -c "import json;print(json.load(open('apps/mochi-desktop/src-tauri/tauri.conf.json'))['version'])")
  require=()
  [ "${MOCHI_MENU_REQUIRED:-0}" = 1 ] && require=(-Require)
  powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File packaging/msix/build-menu-package.ps1 \
    -Version "$menu_version" -OutDir "$menu" "${require[@]}"
fi

# 3c. The user guide (audit F8): docs/user converted to static, offline HTML. It is installed as
# the resource `guide/` (NSIS: <install dir>\guide\; deb: /usr/lib/MOCHI/guide/), which is where
# Help, User guide looks (apps/mochi-desktop/src-tauri/src/help.rs, GUIDE_RESOURCE). The smoke
# checks assert the file at that path.
guide=target/packaging/guide
rm -rf "$guide"
python3 -I packaging/guide.py "$guide"

# 4. Overlay config: ship the list, the guide, the helper and the CLI inside the installer (merged over tauri.conf.json).
python3 - "$kind" "$licenses" "$guide" "$menu" <<'PY'
import json, os, sys
kind, lic, guide, menu = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
rel = os.path.relpath(lic, "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
guide_rel = os.path.relpath(guide, "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
if kind == "nsis":  # next to the exe: <install dir>\licenses\
    version = json.load(open("apps/mochi-desktop/src-tauri/tauri.conf.json"))["version"]
    dll_rel = os.path.relpath("target/release/mochi_shellext.dll", "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
    cli_rel = os.path.relpath("target/release/mochi.exe", "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
    bundle = {"resources": {rel: "licenses/THIRD-PARTY-LICENSES.txt", guide_rel: "guide", dll_rel: f"mochi-shellext-{version}.dll",
                            cli_rel: "bin/mochi.exe"}}
    # The Windows 11 menu package, its public certificate and the script that registers
    # them, next to the app (the package's external location is the install folder).
    if os.path.isfile(os.path.join(menu, "mochi-menu.msix")):
        for name in ("mochi-menu.msix", "mochi-menu.cer"):
            src = os.path.relpath(os.path.join(menu, name), "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
            bundle["resources"][src] = name
        reg = os.path.relpath("packaging/msix/menu-register.ps1", "apps/mochi-desktop/src-tauri").replace(os.sep, "/")
        bundle["resources"][reg] = "menu-register.ps1"
    bundle["externalBin"] = ["binaries/mochi-foreign-helper"]
else:  # Debian convention
    bundle = {"resources": {guide_rel: "guide"}, "linux": {"deb": {"files": {"/usr/share/doc/mochi/THIRD-PARTY-LICENSES.txt": rel}}}}
    bundle["externalBin"] = ["binaries/mochi-foreign-helper", "binaries/mochi"]  # /usr/bin/mochi
# Release builds only: write the updater's `.sig` files (needs the signing key in the environment).
if os.environ.get("MOCHI_UPDATER_ARTIFACTS") == "1":
    bundle["createUpdaterArtifacts"] = True
json.dump({"bundle": bundle}, open("target/packaging/bundle-overlay.json", "w"), indent=2)
PY

# 5. Bundle. `--ci` keeps the tool non-interactive; the signing environment is read only
# when the overlay above asked for updater artifacts.
cd apps/mochi-desktop/src-tauri
cargo tauri build --ci --bundles "$kind" --config ../../../target/packaging/bundle-overlay.json -- --locked
