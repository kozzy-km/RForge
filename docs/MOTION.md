# Interface motion

Every animation in the editor goes through `src/motion.rs`. Nothing calls
`ctx.animate_*` directly, and nothing animates without checking
`motion::enabled()` first, so **Settings → Interface → Interface animations**
turns the whole thing off in one place. With it off, every helper returns its
final value immediately and allocates nothing.

## Why a module instead of egui's animation map

egui's `ctx.animate_*` returns the *target* on the very first call, so it cannot
animate a first appearance: a window that has never been drawn pops in at full
opacity. Entrances here are driven from an `Instant` instead
(`motion::progress(elapsed, dur)`), which needs no seeding frame. Exits are
driven by keeping the thing alive for a beat after its owner says it is gone.

## Timings

| Constant | Seconds | Used for |
|---|---|---|
| `HOVER` | 0.13 | hover washes, card lift |
| `PRESS` | 0.10 | press scale |
| `CARD` | 0.20 | card surfaces |
| `PANEL` | 0.26 | panel bodies, Start Page section changes |
| `WINDOW` | 0.30 | window entrances |
| `ENTER` | 0.55 | large surfaces (wizard, bootstrapper) |
| `window_fx::EXIT` | 0.22 | window exits — shorter than the entrance, so leaving feels decisive |
| `list_fx::IN` / `OUT` | 0.20 / 0.16 | search results arriving / leaving |
| `splash::INTRO_END` | 1.80 | the startup wordmark |

Easing is `out_cubic` (`motion::ease_out`); `motion::spring` overshoots to about
1.10 for things that should feel physical.

## Modules

- **`motion.rs`** — the switch, the easings, and paint helpers. `radial_glow`
  draws a triangle fan with per-vertex alpha rather than stacked translucent
  discs, which band visibly on a phone panel. `gradient` is a two-triangle
  linear falloff. `stagger(i, n, t, spread)` delays item `i` of `n`.
- **`window_fx.rs`** — entrance *and exit* for floating surfaces. `show` wraps
  `egui::Window`; `phase` exposes the same state machine to callers that drive
  their own geometry (the Settings dialog, the Area-based popups). A closed
  window keeps drawing for `EXIT` with `interactable(false)`, so the real
  content fades out instead of a grey ghost of its title bar.
- **`list_fx.rs`** — presence per row for live search. Rows that stop matching
  collapse and fade; new matches grow in, staggered 9 ms apart. The caller
  allocates `height * presence`, so the rows below slide into the gap instead
  of jumping. Leaving rows are capped at 16.
- **`start_fx.rs`** — the Start Page's layout metrics and motion. One scale from
  the viewport's **short side** sizes the chrome, the type and the card grid;
  the column count is whatever fits after the rail, never fewer than two.
- **`splash.rs`** — the startup wordmark drawing itself, from the generated
  outlines in `brand_paths.rs`.

## Rules when adding motion

1. **Gate on `motion::enabled()`.** A new animation that ignores the switch is a
   bug, not a feature.
2. **Never rebuild a `Color32` from `r()/g()/b()`.** `Color32` is premultiplied;
   use `motion::fade` or `gamma_multiply`, or the colour shifts as it fades.
3. **Keep hit rects stable.** Animate what is painted, not what is allocated,
   unless the allocation *is* the animation (collapsing rows). A card that lifts
   must not move its own click target.
4. **Do not feed an offset back into stored state.** `window_fx` applies its
   position offset against a remembered base, and drops it while the window is
   being dragged, so the animation can never drift the window away.
5. **Restore `Ui` state.** If a row narrows the clip rect or lowers the opacity,
   put both back before anything else draws (`Painter::restore` in
   `src/properties.rs`).
6. **Tests that flip the switch take `motion::test_support::toggle_guard()`.**
   Cargo runs tests in parallel threads; without the lock a test that disables
   motion flakes the animation tests running beside it.

## CI

`.github/workflows/android-apk.yml` runs `motion::`, `splash::`, `window_fx::`,
`list_fx::` and `start_fx::` unit tests on the host. The modules are registered
unconditionally in `src/lib.rs` for that reason, even where only Android
instantiates them.
