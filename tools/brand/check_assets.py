#!/usr/bin/env python3
"""Guard the RForge brand wiring.

The logo lives in four places that have to agree: the Rust `include_bytes!`
embeds, the Windows resource in build.rs, the Android manifest icon, and the
Linux/macOS packaging scripts. Renaming the art without updating all of them
breaks a build that no unit test covers, so CI checks the references here.

Run from the repository root:  python3 tools/brand/check_assets.py
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
ICONS = ROOT / "assets" / "icons"

failures: list[str] = []


def check(cond: bool, msg: str) -> None:
    if not cond:
        failures.append(msg)


def read(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


# 1. Every embedded mark must exist on disk.
icons_rs = read("src/icons.rs")
embeds = re.findall(r'include_bytes!\("(\.\./[^"]+)"\)', icons_rs)
check(len(embeds) >= 4, f"expected the app icon plus three marks, found {len(embeds)}")
for rel in embeds:
    path = (ROOT / "src" / rel).resolve()
    check(path.is_file(), f"src/icons.rs embeds a missing file: {rel}")

# 2. Windows resource icon.
build_rs = read("build.rs")
for rel in re.findall(r'"(assets/icons/[^"]+\.ico)"', build_rs):
    check((ROOT / rel).is_file(), f"build.rs references a missing icon: {rel}")

# 3. Android launcher icon (path is relative to the manifest's own directory).
manifest_rel = "crates/rustudio-android/manifest.yaml"
manifest = read(manifest_rel)
m = re.search(r"^icon:\s*(\S+)", manifest, re.M)
check(m is not None, "the Android manifest declares no icon")
if m:
    path = (ROOT / "crates" / "rustudio-android" / m.group(1)).resolve()
    check(path.is_file(), f"Android manifest icon is missing: {m.group(1)}")

# 4. Linux packaging: every installed size needs a source PNG, and the vector
#    must exist. The *installed* name stays `rustudio` because assets/linux/
#    rustudio.desktop says Icon=rustudio and test-package.py asserts it.
install_sh = read("install.sh")
sizes_m = re.search(r'^sizes="([^"]+)"', install_sh, re.M)
check(sizes_m is not None, "install.sh no longer declares its icon sizes")
if sizes_m:
    for size in sizes_m.group(1).split():
        check(
            (ICONS / f"rforge-{size}.png").is_file(),
            f"install.sh installs size {size} but assets/icons/rforge-{size}.png is missing",
        )
for rel in re.findall(r'"\$repo/(assets/icons/[^"]+)"', install_sh):
    if "$" in rel:
        continue
    check((ROOT / rel).is_file(), f"install.sh references a missing file: {rel}")
check(
    "Icon=rustudio" in read("assets/linux/rustudio.desktop"),
    "the desktop entry's Icon= no longer matches the installed icon name",
)

# 5. macOS bundle: the loop copies each size and its @2x double.
bundle_sh = read("tools/macos/bundle.sh")
mac_sizes = re.findall(r"for s in ([0-9 ]+);", bundle_sh)
check(bool(mac_sizes), "bundle.sh no longer declares its iconset sizes")
for group in mac_sizes:
    for s in group.split():
        for n in (int(s), int(s) * 2):
            check(
                (ICONS / f"rforge-{n}.png").is_file(),
                f"bundle.sh needs assets/icons/rforge-{n}.png",
            )

# 6. README images.
readme = read("README.md")
for rel in re.findall(r'<img src="([^"]+)"', readme):
    if rel.startswith(("http://", "https://")):
        continue
    check((ROOT / rel).is_file(), f"README.md points at a missing image: {rel}")

# 7. No old logo art left behind.
stale = sorted(p.name for p in ICONS.glob("rustudio-*"))
check(not stale, f"old Rustudio logo art still present: {', '.join(stale)}")
check(
    "rustudio-splash-rare" not in icons_rs,
    "the removed splash Easter egg is still referenced in src/icons.rs",
)

if failures:
    for f in failures:
        print(f"::error::{f}")
    sys.exit(1)
print(f"brand assets OK ({len(embeds)} embedded marks, {len(list(ICONS.glob('rforge-*')))} icon files)")
