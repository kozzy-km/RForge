<p align="center">
  <img src="assets/icons/rustudio-256.png" width="120" alt="RForge icon">
</p>

<h1 align="center">RForge</h1>

<p align="center">
  <a href="https://github.com/kozzy-km/RForge/releases"><img src="https://img.shields.io/badge/download-APK-00A2FF" alt="Download the APK"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://discord.gg/8EX6cpgsRx"><img src="https://img.shields.io/badge/Discord-community-5865F2?logo=discord&logoColor=white" alt="Join the Discord"></a>
</p>

**RForge is a native Roblox Studio for Android, written in Rust** — open, edit
and play Roblox places with real Luau, physics, characters and touch controls,
right on your phone or tablet.

It began as a fork of the excellent
[**Rustudio-Android**](https://github.com/GoyDevv/Rustudio-Android) port, and it
exists to do one thing well: **reshape that port into a cleaner, friendlier,
fully multilingual Studio** that feels good to use on a small screen. RForge is
a community project — every improvement is meant to give back to the same
ecosystem it grew from.

> Status: beta. It is a portable Studio experience, not a replacement for
> desktop Studio, and it keeps getting better release by release.

---

## Why RForge

Upstream already brought Studio to Android. RForge focuses on the parts that
make it *pleasant* to live in every day:

- **Speaks your language.** A first-launch language picker and full-app
  translation in **10 languages** — English, Español, Português, Français,
  Deutsch, Italiano, Русский, 日本語, 한국어 and 简体中文 — covering the Start
  Page, ribbon, menus, panels, Settings and the bootstrapper. Switch any time in
  **Settings → Interface → Language**. See [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
- **A calm, Studio-style look.** RForge ships a clean **Studio** light theme by
  default — soft white surfaces, near-black text and a restrained blue accent,
  modeled on Roblox Studio and easy on the eyes. The original dark theme (and
  Light, a seasonal Christmas theme, and your own imported XML themes) remain
  one tap away in **Settings → Themes**.
- **Installs beside the original.** Its own package identity means RForge lives
  **side-by-side** with upstream rustudio, and its in-app updater reads
  **RForge's own releases**, so an update replaces RForge in place — it never
  installs the original next to it.

## Where RForge is headed

The north star is a Studio that respects the fact that you are holding the real
target device. Near-term work includes a **local file handoff** — share the
current `.rbxl` / `.rbxm` straight to another app, or send it to a PC on the same
Wi-Fi by scanning a QR — so your work is never trapped on the phone. Ideas and
contributions are welcome on the [Discord](https://discord.gg/8EX6cpgsRx) and in
issues.

---

## What you can do

- **Edit** with Explorer, Properties, Output and script tabs; move / scale /
  rotate tools with drag-duplicate; terrain brushes; pop-out panels; undo/redo.
- **Play / Run** places with separate server and client, remotes, a physics
  solver, R15/R6 characters, sounds, tweens and 2D/3D GUIs.
- **Script** in real Luau with broad engine-API coverage
  ([docs/ENGINE-GAPS.md](docs/ENGINE-GAPS.md)).
- **Touch-first** controls: an edit-mode joystick, touch-look camera and
  pinch-to-zoom, with multi-touch isolation so panels never leak into 3D
  navigation.
- **Files**: `.rbxl` / `.rbxlx` places, `.rbxm` / `.rbxmx` models, and project
  folders (`*.project.json` with Rojo/Argon sync rules).
- **Roblox cloud**: open your places, save/publish to your experiences, browse
  the Creator Store and your inventory, load assets and avatars, use DataStores
  and join Team Create.
- **Graphics** you control: native Vulkan 1.1+ / OpenGL ES 3.0+, tile-memory
  optimized passes, SSAO, shadows and a live performance overlay
  ([docs/ANDROID.md](docs/ANDROID.md)).

## Get RForge

Every push builds a universal (**arm64-v8a + x86_64**) APK in
[CI](.github/workflows/android-apk.yml); tagged `v*` builds publish it to the
[Releases page](https://github.com/kozzy-km/RForge/releases), which the in-app
updater reads.

1. Download `rforge-v<version>-universal-release.apk` from Releases.
2. Open it on your device to install (or `adb install <apk>`).

### Build from source

Requires a stable Rust toolchain (1.95+) and the Android NDK/SDK:

```bash
rustup target add aarch64-linux-android
cargo install xbuild
CARGO_PROFILE_RELEASE_LTO=thin x build -p rustudio-android \
  --platform android --arch arm64 --format apk --release
```

Full NDK/SDK setup, touch architecture and device debugging live in
[docs/ANDROID.md](docs/ANDROID.md).

## Signing in

Everything works signed out. To open cloud places or load private assets, tap
the account button (top right) and choose **Sign in with your browser** — RForge
shows a code you confirm on roblox.com — or supply a `.ROBLOSECURITY` cookie.
Details in [docs/AUTH.md](docs/AUTH.md).

## Credits

RForge stands on the shoulders of:

- [**Rustudio-Android**](https://github.com/GoyDevv/Rustudio-Android) by GoyDevv —
  the Android port this project forks and builds upon. Thank you.
- [**rustudio**](https://github.com/rustudio-org/rustudio/) by
  [rippelz](https://github.com/rippelz/) — the desktop original, now also heading
  to iOS. Please check out and support that work too.

Full asset, license and vendored-crate attributions are in
[CREDITS.md](CREDITS.md) and [NOTICE.md](NOTICE.md).

## Contributing

Contributions are very welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md)
first — it covers the architecture, mobile/graphics rules and the test
checklist — then say hi on the [Discord](https://discord.gg/8EX6cpgsRx).

## Roblox Terms of Use & compliance

RForge strictly respects Roblox's Terms of Use. It is for legitimate local
editing, local Play testing, and authorized Roblox Cloud / Team Create
workflows only. We do not tolerate unauthorized live-server clients, game
ripping (`saveinstance`), or anti-cheat/DRM circumvention, and we do not
associate with forks or contributors that break those rules.

## Not affiliated with Roblox

RForge is an independent project, not made, endorsed or supported by Roblox
Corporation. "Roblox" and "Roblox Studio" are trademarks of Roblox Corporation.
This repository does not redistribute Roblox Studio or its content; Studio's
built-in content (fonts, textures, avatar parts, `ReflectionMetadata.xml`) is
downloaded from Roblox's CDN on first launch and is never redistributed here.

## License

[**GPL-3.0-or-later**](LICENSE), with a GPLv3 Section 7 linking exception for the
optional Discord Social SDK. Like upstream Rustudio-Android, RForge is **not**
dual-licensed under MIT: all RForge modifications, the Android port code and
distributed builds are governed by `GPL-3.0-or-later`. [LICENSE-MIT](LICENSE-MIT)
is retained only to satisfy the original upstream MIT notice for the pre-fork
baseline; vendored crates in `vendor/` keep their own licenses. See
[NOTICE.md](NOTICE.md).
