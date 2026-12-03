# Localization (i18n)

Rustudio Reforge ships a small, fast localization layer that applies a single
chosen language across the **whole** app — the first-launch picker, the
Bootstrapper, the Start Page, the Studio ribbon and menus, the docked and
floating panels, the player chrome and the settings dialog.

## How it works

- **`crates/rustudio-core/src/i18n.rs`** is the runtime. The English string is
  the key: `i18n::t("Save")` returns the translation for the active language,
  or the English key when the language is English, the key is unknown, or that
  cell is untranslated. It returns a `Cow<'_, str>` that borrows in every case
  and converts straight into egui's `WidgetText` / `RichText`, so a call site is
  just `ui.label(t("Save"))` with no extra allocation.
- The active language lives in an `AtomicU8`, so `t` is **lock-free** — it is
  called thousands of times per frame while drawing the Studio chrome.
- **`crates/rustudio-core/src/i18n_entries.rs`** is the generated table: a
  sorted `&[(&str, [&str; 9])]`, binary-searched on each call. English is the
  key; the nine columns are, in order, `es, pt, fr, de, it, ru, ja, ko, zh`.
  An empty cell falls back to English, so a partial translation never shows a
  blank label.

## Languages

| Code | Language            |
|------|---------------------|
| en   | English (source)    |
| es   | Español             |
| pt   | Português           |
| fr   | Français            |
| de   | Deutsch             |
| it   | Italiano            |
| ru   | Русский             |
| ja   | 日本語               |
| ko   | 한국어               |
| zh   | 简体中文 (Simplified) |

`Language::ALL` (in `i18n.rs`) and `LANGUAGES` (in
`crates/rustudio-core/src/rustudio_settings.rs`) must stay in the same order.

## First launch and Settings

- On the first launch after install, `src/language_picker.rs` shows a clean
  full-screen picker (before the Bootstrapper and Start Page). Tapping a row
  previews that language live; **Continue** persists it via
  `i18n::set_and_persist`, which writes the `"language"` key and flushes
  immediately so the choice survives an Android process death.
- On later launches a language is already saved, so the picker stays hidden.
  `i18n::load_from_settings()` applies the saved language at startup.
- The choice is changeable any time in **Settings → rustudio → Interface →
  Language** (the `language` option in `rustudio_settings::OPTS`). Selecting a
  language there calls `i18n::set_and_persist` and the whole UI re-renders in
  the new language on the next frame.
- `RUSTUDIO_LANG=<code>` forces a language (env wins, for harnesses and
  screenshots) and suppresses the first-launch picker.

## Where strings are translated

Localization happens at the **render sites**, not in the static data tables,
so internal keys (action ids, rect keys, panel ids) stay stable in English:

- Ribbon: `studio_ribbon.rs` `ribbon_button()` / `rb_icon()` / `rb()`; tab and
  run-type labels; the Import, Part, Constraint and Anchor popups; the dragger
  settings menu; the top-row tooltips (Play/Stop/Undo/Redo/Duplicate/Delete,
  Device Emulator, Plugin Mode); and the Collaborate pill.
- Menus: `studio_actions.rs` `menu_item_at()`, `menu_metrics()`, `sub_label()`
  and the menu-bar titles.
- Start Page: `start_page.rs` pill/button helpers, nav rows, fold headers and
  body text.
- Explorer: `explorer.rs` the Server/Client view switch, search box, multi-select
  bar, and the whole right-click context menu (Cut/Copy/Paste, Copy As, Solid
  Modeling, Insert, Hierarchy, Save / Export, …) via its `item` helper.
- Output: `output_panel.rs` the settings popup (Show Timestamp/Context/Source,
  Collapse Duplicates, Clear On Play), filter box and tooltips.
- Game menu (in-Play Esc menu): `game_menu.rs` tabs, Reset/Leave/Resume and the
  confirmation dialogs, Settings rows, Report Abuse, Captures/People empty
  states, and the Help keyboard-reference action names (key bindings stay as-is).
- Account: `account_ui.rs` sign-in/sign-out, the browser device-code flow,
  account switching/removal and the footer facts.
- Play: `play.rs` the Play/Run session titles, the "viewing Server/Client" status,
  the character-source and animation info messages, and runtime error prefixes.
- Panels: the dock tab titles (`app.rs` `TabViewer::title`), the Properties
  title (`properties.rs` `panel_title`), floating-window titles and the
  Minimize/Dock/Close title-bar buttons (`mobile_windows.rs`).
- Bootstrapper: `src/android/bootstrapper.rs`.
- Settings: `studio_settings.rs` option labels/descriptions, category headers
  and page names — both the rustudio options (`OPTS`) and the Roblox Studio
  settings (`DEFS`, rendered through `paint_clipped_label`/`paint_category`).

### What stays in English

Internal identifiers are never translated: action ids, rect/id keys, Roblox
class names (`Part`, `WeldConstraint`, …), property names (`AnchorPoint`,
`PrimaryPart`), key bindings (`W/Up Arrow`, `Ctrl+Z`), and a small set of deeply
technical Studio physics/network debug flags (e.g. `Are Anchors Shown`,
`Inbound Jitter (0-500ms)`, `Print PhysicsErrors`) keep their canonical English
names. Any key without a translation falls back to English automatically, so a
partial translation never shows a blank label.

## Adding or editing a string

1. Add or edit an `add(key, es, pt, fr, de, it, ru, ja, ko, zh)` row in
   `tools/i18n/gen_i18n.py` (core vocabulary) or `tools/i18n/extra_entries.py`
   (ribbon, menus, bootstrapper, Start Page, panels, settings). The key must be
   the exact English string the UI passes to `t()`. Keys must be unique.
2. Regenerate the table from the repo root:

   ```sh
   python3 tools/i18n/gen_i18n.py
   ```

   This rewrites `crates/rustudio-core/src/i18n_entries.rs` (sorted, deduped by
   the generator's `add` assertion). Do not edit that file by hand.
3. At the UI site, wrap the English literal: `t("My label")` (import
   `rustudio_core::i18n::t`, or use the fully-qualified path).
4. `cargo test -p rustudio-core --lib i18n` checks the table is sorted, the
   column count matches the language count, codes round-trip, and known keys
   translate. CI runs this in the `android-checks` job.

## Adding a language

1. Add a variant to `Language` in `i18n.rs` (next discriminant), its entry in
   `Language::ALL`, and its `code()` / `native_name()` / `english_name()` arms.
2. Bump `NUM_TRANSLATIONS` and add a column to every row (the generator's
   `add` takes one more argument), then add the matching `(code, native)` pair
   to `LANGUAGES` in `rustudio_settings.rs`.
3. Regenerate and run the i18n tests.
