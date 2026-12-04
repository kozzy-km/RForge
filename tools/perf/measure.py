#!/usr/bin/env python3
"""Capture, summarise and compare RForge profiler runs (phase E1).

`docs/PROFILING.md` is the reference for the file formats and the noise rule;
`docs/PERF_AUDIT.md` §E1 is the rule this script enforces: **no optimization
without a capture that shows where the time goes, and no claim of a win without
an A/B that clears the noise floor.**

Three things it does that are easy to get wrong by hand:

1. **A/A first.** Two captures of the *same* binary establish this machine's
   noise floor. If the same build "differs" from itself, an A/B of two builds on
   that machine proves nothing, and the script says so instead of printing a
   percentage.
2. **The UI total.** The editor chrome is spread over a dozen scopes (E1 added
   the floating windows, the panel cache and the exit faders). `ui_summary`
   adds them up per category so "the UI costs X ms/frame" is a number you can
   read, and lists the chrome's counters next to it.
3. **The verdict comes from the CLI**, which already applies the 3-standard-error
   + magnitude rule. This script never invents its own significance test; it
   reads `verdict` and refuses to call `noise` a win.

    # one capture of the editor on a large place, summarised
    python3 tools/perf/measure.py --bin rustudio --place /tmp/perf-large.rbxlx \\
        --out /tmp/e1 --mode play --seconds 10 --instr

    # A/A noise floor, then A/B against another build
    python3 tools/perf/measure.py --bin rustudio --place ... --out /tmp/e1 --aa
    python3 tools/perf/measure.py --bin rustudio-new --place ... --out /tmp/e1 \\
        --against /tmp/e1/base-a.rsprof

    # engine only, no chrome (the docs/PROFILING.md recipe)
    python3 tools/perf/measure.py --bin rustudio --place ... --out /tmp/e1 --no-ui

    # only re-read captures already on disk (no RForge needed)
    python3 tools/perf/measure.py --report /tmp/e1/base-a.rsprof
    python3 tools/perf/measure.py --diff /tmp/e1/base-a.rsprof /tmp/e1/base-b.rsprof

The default capture keeps the editor's UI **on**: `--headless` is only legal with
`--no-ui`, and `--no-ui` never draws the panels, so it cannot measure them. On
Linux `--profile-capture` re-runs the app inside gamescope, so no display is
needed either way.

`--self-test` exercises the pure helpers on synthetic report/diff JSON, so CI
checks this script without a GPU, a display or a place file.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys

REPORT_SCHEMA = "rustudio-profile-report/1"
DIFF_SCHEMA = "rustudio-profile-diff/1"

# The chrome's counters (src/ui_profile.rs). Kept in one place so the summary
# and the docs cannot drift apart.
UI_COUNTERS = [
    "dock tabs",
    "floating windows",
    "floating windows minimized",
    "popped-out windows",
    "panel snapshots",
    "panel ghosts",
    "exit ghosts",
    "ui animating",
]

# Scopes that must appear in any capture of the editor with UI on. A missing one
# means the capture was taken with --no-ui (the chrome never drew) or the
# instrumentation was dropped; either way the UI total would be misleading.
UI_SCOPES_REQUIRED = ["dock_panels"]
UI_SCOPES_CONDITIONAL = [
    "panel_replay", "panel_capture", "panel_anim_draw", "panel_windows",
    "ui_floating_windows", "ui_floating_body", "ui_floating_exit",
    "panel_fx_tick", "panel_fx_ghosts", "ui_exit_fx", "ui_exit_fx_capture",
    "ui_exit_fx_fade", "ui_counters",
]


# ------------------------------------------------------------------ pure helpers

def ui_summary(report: dict) -> dict:
    """The editor chrome's cost per frame, from a `--profile-report --json`.

    Sums *self* cost (children excluded), so a parent and its children are not
    counted twice. `by_category` covers every category, so the UI share of the
    frame is visible next to Render / Physics / Script.
    """
    unit = report.get("capture", {}).get("unit", "ms")
    key = "self_minstr_per_frame" if unit == "instr" else "self_ms_per_frame"
    scopes = report.get("scopes", [])
    by_category: dict[str, float] = {}
    ui_scopes = []
    for s in scopes:
        cost = float(s.get(key) or 0.0)
        cat = s.get("category", "Other")
        by_category[cat] = by_category.get(cat, 0.0) + cost
        if cat == "UI":
            ui_scopes.append({
                "name": s.get("name", ""),
                "self": round(cost, 4),
                "calls_per_frame": s.get("calls_per_frame", 0.0),
                "source": s.get("source", ""),
            })
    ui_scopes.sort(key=lambda s: -s["self"])
    names = {s.get("name") for s in scopes}
    counters = {c["name"]: c for c in report.get("counters", []) if "name" in c}
    missing = [n for n in UI_SCOPES_REQUIRED if n not in names]
    present = [n for n in UI_SCOPES_CONDITIONAL if n in names]
    render = report.get("frames", {}).get("render", {})
    frame_ms = float(render.get("mean_ms") or 0.0)
    ui_total = by_category.get("UI", 0.0)
    return {
        "unit": unit,
        "scope_cost_key": key,
        "by_category": {k: round(v, 4) for k, v in sorted(by_category.items(), key=lambda kv: -kv[1])},
        "ui_total_per_frame": round(ui_total, 4),
        # Only meaningful when both numbers are ms.
        "ui_share_of_frame_pct": (
            round(ui_total * 100.0 / frame_ms, 2) if unit == "ms" and frame_ms > 0 else None
        ),
        "ui_scopes": ui_scopes,
        "ui_counters": {
            n: {"mean": counters[n].get("mean"), "max": counters[n].get("max"),
                "last": counters[n].get("last")}
            for n in UI_COUNTERS if n in counters
        },
        "required_scopes_missing": missing,
        "conditional_scopes_present": present,
        "no_ui_capture": bool(missing),
        "truncated": len(scopes) < 1,
    }


def ab_verdict(diff: dict, aa: dict | None = None) -> dict:
    """Read a `--profile-diff --json` and decide what may be claimed.

    The CLI already applied its noise rule; this only refuses to call a win
    that the machine's own A/A spread could explain. `aa` is the diff of two
    captures of the *same* build (see `--aa`).
    """
    main = diff.get("main_lane_busy_per_frame", {})
    unit = diff.get("unit", "ms")
    verdict = main.get("verdict", "noise")
    delta_pct = main.get("delta_pct")
    aa_pct = None
    trustworthy = True
    reasons = []
    if aa is not None:
        aa_main = aa.get("main_lane_busy_per_frame", {})
        aa_pct = aa_main.get("delta_pct")
        if aa_main.get("verdict") in ("slower", "faster"):
            trustworthy = False
            reasons.append(
                "the A/A control (the same build against itself) came out "
                f"{aa_main.get('verdict')} ({aa_pct}%): this machine is too noisy "
                "for an A/B in this unit — use --instr, a longer --seconds, or a quieter machine"
            )
        if isinstance(aa_pct, (int, float)) and isinstance(delta_pct, (int, float)):
            if abs(delta_pct) <= abs(aa_pct):
                trustworthy = False
                reasons.append(
                    f"the change ({delta_pct}%) is no larger than this machine's own "
                    f"A/A spread ({aa_pct}%)"
                )
    if diff.get("a", {}).get("build") and diff.get("b", {}).get("build"):
        if diff["a"]["build"] == diff["b"]["build"]:
            reasons.append("both captures are the same build: this is an A/A, not an A/B")
    if unit != "instr":
        reasons.append("compared in ms: prefer --instr for anything under ~30%")
    claim = "noise"
    if trustworthy and verdict in ("slower", "faster"):
        claim = verdict
    return {
        "unit": unit,
        "main_busy_a": main.get("a"),
        "main_busy_b": main.get("b"),
        "delta": main.get("delta"),
        "delta_pct": delta_pct,
        "cli_verdict": verdict,
        "aa_delta_pct": aa_pct,
        "claim": claim,
        "trustworthy": trustworthy,
        "notes": reasons + list(diff.get("notes", [])),
        "regressions": [
            {"name": s["name"], "delta": s["delta"], "delta_pct": s.get("delta_pct"),
             "source": s.get("source", "")}
            for s in diff.get("scopes", []) if s.get("verdict") == "slower"
        ],
        "improvements": [
            {"name": s["name"], "delta": s["delta"], "delta_pct": s.get("delta_pct"),
             "source": s.get("source", "")}
            for s in diff.get("scopes", []) if s.get("verdict") == "faster"
        ],
    }


def format_summary(summary: dict) -> str:
    lines = [f"unit: {summary['unit']} per frame"]
    lines.append("by category (self):")
    for cat, cost in summary["by_category"].items():
        lines.append(f"  {cat:<12} {cost:>10.4f}")
    share = summary["ui_share_of_frame_pct"]
    tail = f"  ({share}% of the frame)" if share is not None else ""
    lines.append(f"UI total: {summary['ui_total_per_frame']}{tail}")
    if summary["no_ui_capture"]:
        lines.append(
            "WARNING: " + ", ".join(summary["required_scopes_missing"])
            + " never ran — the chrome did not draw (a --no-ui capture)."
            " The UI total is not the editor's cost; capture with the UI on."
        )
    if summary["ui_scopes"]:
        lines.append("UI scopes:")
        for s in summary["ui_scopes"]:
            lines.append(f"  {s['name']:<24} {s['self']:>10.4f}  x{s['calls_per_frame']}")
    if summary["ui_counters"]:
        lines.append("chrome counters (mean / max / last):")
        for name, c in summary["ui_counters"].items():
            lines.append(f"  {name:<28} {c['mean']} / {c['max']} / {c['last']}")
    return "\n".join(lines)


def format_verdict(v: dict) -> str:
    lines = [
        f"main busy per frame ({v['unit']}): {v['main_busy_a']} -> {v['main_busy_b']}"
        f"  ({v['delta']}, {v['delta_pct']}%)",
        f"CLI verdict: {v['cli_verdict']}   claim: {v['claim']}",
    ]
    if v["aa_delta_pct"] is not None:
        lines.append(f"A/A spread on this machine: {v['aa_delta_pct']}%")
    for n in v["notes"]:
        lines.append(f"note: {n}")
    for title, rows in (("regressions", v["regressions"]), ("improvements", v["improvements"])):
        if rows:
            lines.append(f"{title}:")
            for r in rows:
                lines.append(f"  {r['name']:<24} {r['delta']:>10}  {r['delta_pct']}%  {r['source']}")
    return "\n".join(lines)


# ------------------------------------------------------------------ running RForge

def run(cmd: list[str], env: dict | None = None, timeout: int = 1800) -> str:
    print("+ " + " ".join(cmd), flush=True)
    proc = subprocess.run(cmd, capture_output=True, text=True,
                          env=dict(os.environ, **(env or {})), timeout=timeout)
    if proc.returncode != 0:
        sys.stderr.write(proc.stdout + proc.stderr)
        raise SystemExit(f"command failed ({proc.returncode}): {' '.join(cmd)}")
    return proc.stdout


def capture_cmd(bin_path: str, place: str, out: str, seconds: float, mode: str,
                instr: bool, no_ui: bool, window: str | None = None,
                fixed_dt: str | None = None) -> list[str]:
    """The command line for one capture.

    The editor's chrome needs a window: `--headless` is only legal with
    `--no-ui` (src/lib.rs refuses the pair), and `--no-ui` never draws the
    panels, so a `--no-ui` capture cannot measure them. With the UI on,
    `--profile-capture` makes the run a test run, which on Linux re-runs itself
    inside gamescope — no display needed.
    """
    cmd = [bin_path, place, "--profile-capture", out, "--seconds", str(seconds)]
    if mode == "play":
        cmd.append("--play")
    if no_ui:
        cmd += ["--no-ui", "--headless"]
    elif window:
        cmd += ["--window", window]
    if fixed_dt:
        cmd += ["--fixed-dt", fixed_dt]
    if instr:
        cmd.append("--instr")
    return cmd


def capture(bin_path: str, place: str, out: str, seconds: float, mode: str,
            instr: bool, no_ui: bool, warmup: float | None,
            window: str | None = None, fixed_dt: str | None = None) -> str:
    """Run one capture and return its path."""
    cmd = capture_cmd(bin_path, place, out, seconds, mode, instr, no_ui, window, fixed_dt)
    env = {"RUSTUDIO_NO_AUDIO": "1"}
    if warmup is not None:
        env["RUSTUDIO_BENCH_WARMUP"] = str(warmup)
    run(cmd, env)
    if not os.path.exists(out):
        raise SystemExit(f"{out} was not written")
    return out


def report(bin_path: str, cap: str, top: int = 200) -> dict:
    return json.loads(run([bin_path, "--profile-report", cap, str(top), "--json"]))


def diff(bin_path: str, a: str, b: str, top: int = 200) -> dict:
    return json.loads(run([bin_path, "--profile-diff", a, b, str(top), "--json"]))


# ------------------------------------------------------------------ self-test

def _fake_report(unit="ms", scopes=None, counters=None, mean_ms=16.0):
    key = "self_minstr_per_frame" if unit == "instr" else "self_ms_per_frame"
    scopes = scopes if scopes is not None else [
        {"name": "dock_panels", "category": "UI", key: 2.0, "calls_per_frame": 1.0, "source": "src/app.rs:1"},
        {"name": "ui_floating_windows", "category": "UI", key: 1.5, "calls_per_frame": 1.0, "source": "src/mobile_windows.rs:1"},
        {"name": "ui_floating_body", "category": "UI", key: 1.0, "calls_per_frame": 2.0, "source": "src/mobile_windows.rs:2"},
        {"name": "panel_replay", "category": "UI", key: 0.25, "calls_per_frame": 3.0, "source": "src/panel_cache.rs:1"},
        {"name": "vp_render", "category": "Render", key: 6.0, "calls_per_frame": 1.0, "source": "crates/x.rs:1"},
        {"name": "physics_step", "category": "Physics", key: 3.0, "calls_per_frame": 1.0, "source": "crates/y.rs:1"},
    ]
    counters = counters if counters is not None else [
        {"name": n, "category": "UI", "unit": "Count", "min": 0, "mean": 1, "max": 2, "last": 1}
        for n in UI_COUNTERS
    ]
    return {
        "schema": REPORT_SCHEMA,
        "capture": {"unit": unit},
        "frames": {"render": {"mean_ms": mean_ms}},
        "scopes": scopes,
        "counters": counters,
    }


def _fake_diff(verdict="noise", pct=1.0, unit="ms", build_a="aaa", build_b="bbb", scopes=None):
    return {
        "schema": DIFF_SCHEMA,
        "a": {"build": build_a, "file": "a.rsprof"},
        "b": {"build": build_b, "file": "b.rsprof"},
        "unit": unit,
        "notes": [],
        "main_lane_busy_per_frame": {"unit": unit, "a": 10.0, "b": 10.0 + pct / 10.0,
                                     "delta": pct / 10.0, "delta_pct": pct, "verdict": verdict},
        "scopes": scopes if scopes is not None else [
            {"name": "panel_capture", "delta": 0.4, "delta_pct": 40.0, "verdict": "slower", "source": "src/panel_cache.rs:1"},
            {"name": "panel_replay", "delta": -0.3, "delta_pct": -30.0, "verdict": "faster", "source": "src/panel_cache.rs:2"},
            {"name": "vp_render", "delta": 0.01, "delta_pct": 0.2, "verdict": "noise", "source": "crates/x.rs:1"},
        ],
        "counters": [],
    }


def self_test() -> int:
    failures = []

    def check(ok, what):
        if not ok:
            failures.append(what)

    # --- ui_summary
    s = ui_summary(_fake_report())
    check(s["ui_total_per_frame"] == 4.75, f"UI self costs add up: {s['ui_total_per_frame']}")
    check(s["by_category"]["Render"] == 6.0, "Render is its own category")
    check(s["ui_share_of_frame_pct"] == round(4.75 * 100 / 16.0, 2), "the UI share of the frame")
    check([x["name"] for x in s["ui_scopes"]][0] == "dock_panels", "UI scopes are sorted by cost")
    check(not s["no_ui_capture"], "dock_panels present: the chrome drew")
    check(len(s["ui_counters"]) == len(UI_COUNTERS), "every chrome counter is reported")
    check("ui_floating_windows" in s["conditional_scopes_present"], "the floating pass is listed")

    # A parent and its child are both self cost, so they add without double counting.
    child = ui_summary(_fake_report(scopes=[
        {"name": "dock_panels", "category": "UI", "self_ms_per_frame": 3.0, "incl_ms_per_frame": 9.0},
        {"name": "explorer", "category": "UI", "self_ms_per_frame": 6.0, "incl_ms_per_frame": 6.0},
    ]))
    check(child["ui_total_per_frame"] == 9.0, "self cost, not inclusive, is summed")

    # --no-ui: no dock scope at all, so the total must be flagged, not trusted.
    n = ui_summary(_fake_report(scopes=[
        {"name": "vp_render", "category": "Render", "self_ms_per_frame": 6.0},
    ]))
    check(n["no_ui_capture"] and n["required_scopes_missing"] == ["dock_panels"],
          "a --no-ui capture is flagged")
    check(n["ui_total_per_frame"] == 0.0, "no UI cost when the UI never drew")

    # Instructions: the other key, and no ms share.
    i = ui_summary(_fake_report(unit="instr"))
    check(i["scope_cost_key"] == "self_minstr_per_frame", "instr captures use the instruction key")
    check(i["ui_total_per_frame"] == 4.75, "instr costs add up")
    check(i["ui_share_of_frame_pct"] is None, "no ms share for an instruction capture")

    # --- ab_verdict
    v = ab_verdict(_fake_diff("noise", 1.0))
    check(v["claim"] == "noise", "noise is never a win")
    v = ab_verdict(_fake_diff("faster", -22.0, unit="instr"))
    check(v["claim"] == "faster" and v["trustworthy"], "a clear instruction win is claimable")
    check([r["name"] for r in v["regressions"]] == ["panel_capture"], "regressions are listed")
    check([r["name"] for r in v["improvements"]] == ["panel_replay"], "improvements are listed")

    # A machine whose A/A "differs" from itself cannot prove anything.
    noisy = _fake_diff("slower", 9.0, unit="instr", build_a="same", build_b="same")
    v = ab_verdict(_fake_diff("faster", -12.0, unit="instr"), aa=noisy)
    check(v["claim"] == "noise" and not v["trustworthy"], "a noisy A/A blocks the claim")
    check(any("A/A" in n for n in v["notes"]), "and says why")

    # A real win smaller than the machine's own spread is still not a win.
    v = ab_verdict(_fake_diff("faster", -4.0, unit="instr"), aa=_fake_diff("noise", 6.0))
    check(v["claim"] == "noise", "a change inside the A/A spread is not claimable")

    # A clear win bigger than the spread survives.
    v = ab_verdict(_fake_diff("faster", -20.0, unit="instr"), aa=_fake_diff("noise", 3.0))
    check(v["claim"] == "faster", "a win beyond the A/A spread survives")

    # Same build on both sides is an A/A, and says so.
    v = ab_verdict(_fake_diff("faster", -20.0, unit="instr", build_a="x", build_b="x"))
    check(any("same build" in n for n in v["notes"]), "an A/A is labelled")

    # ms comparisons always carry the caveat.
    v = ab_verdict(_fake_diff("slower", 25.0))
    check(any("--instr" in n for n in v["notes"]), "ms comparisons suggest --instr")

    # --- capture_cmd: --headless is only legal with --no-ui, and a UI capture
    # must not pass either, or the chrome never draws.
    ui_cmd = capture_cmd("rustudio", "p.rbxlx", "o.rsprof", 10.0, "play", True, False, "1265x900", "1/60")
    check("--headless" not in ui_cmd and "--no-ui" not in ui_cmd, "a UI capture keeps the window")
    check(ui_cmd[-1] == "--instr" and "--play" in ui_cmd, "play and instr are passed")
    check(ui_cmd[ui_cmd.index("--window") + 1] == "1265x900", "the window size is passed")
    check(ui_cmd[ui_cmd.index("--fixed-dt") + 1] == "1/60", "the fixed step is passed")
    engine_cmd = capture_cmd("rustudio", "p.rbxlx", "o.rsprof", 8.0, "edit", False, True, "1265x900", None)
    check("--no-ui" in engine_cmd and "--headless" in engine_cmd, "--no-ui implies --headless")
    check("--play" not in engine_cmd and "--window" not in engine_cmd, "edit mode, no window size")

    # Formatting must not raise on any of the shapes above.
    for obj in (s, n, i, child):
        check(isinstance(format_summary(obj), str) and obj["unit"] in format_summary(obj),
              "format_summary renders")
    for d in (_fake_diff(), _fake_diff("faster", -20.0, unit="instr")):
        check("claim:" in format_verdict(ab_verdict(d)), "format_verdict renders")

    for what in failures:
        print(f"FAIL: {what}")
    if failures:
        return 1
    print("measure self-test: OK (ui_summary, ab_verdict, A/A gate, formatting)")
    return 0


# ------------------------------------------------------------------ cli

def main(argv=None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--bin", default=os.environ.get("RUSTUDIO", "rustudio"),
                   help="the rustudio binary (default $RUSTUDIO or 'rustudio')")
    p.add_argument("--place", help="the place to measure (a large one; see gen_place.py)")
    p.add_argument("--out", default="e1", help="directory for the captures and JSON")
    p.add_argument("--mode", choices=("edit", "play"), default="play")
    p.add_argument("--seconds", type=float, default=10.0)
    p.add_argument("--warmup", type=float, help="override RUSTUDIO_BENCH_WARMUP (default 3 s)")
    p.add_argument("--instr", action="store_true", help="count instructions (best for A/B)")
    p.add_argument("--no-ui", action="store_true", dest="no_ui",
                   help="engine-only capture (--no-ui --headless): the chrome never draws, "
                        "so the UI total will be flagged as unmeasured")
    p.add_argument("--window", default="1265x900",
                   help="window size for a UI capture, so two runs lay out the same (default 1265x900)")
    p.add_argument("--fixed-dt", dest="fixed_dt",
                   help="pass --fixed-dt (e.g. 1/60) so both captures cover the same simulated frames")
    p.add_argument("--aa", action="store_true", help="take two captures of --bin and report the noise floor")
    p.add_argument("--against", help="an earlier capture to diff the new one against")
    p.add_argument("--report", metavar="CAP", help="only summarise an existing capture")
    p.add_argument("--diff", nargs=2, metavar=("A", "B"), help="only diff two existing captures")
    p.add_argument("--top", type=int, default=200, help="scopes to read from the report/diff")
    p.add_argument("--self-test", action="store_true")
    args = p.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.report:
        print(format_summary(ui_summary(report(args.bin, args.report, args.top))))
        return 0

    if args.diff:
        a, b = args.diff
        print(format_verdict(ab_verdict(diff(args.bin, a, b, args.top))))
        return 0

    if not args.place:
        p.error("--place is required (or use --report / --diff / --self-test)")
    os.makedirs(args.out, exist_ok=True)

    def cap(name):
        return capture(args.bin, args.place, os.path.join(args.out, name),
                       args.seconds, args.mode, args.instr, args.no_ui, args.warmup,
                       args.window, args.fixed_dt)

    a = cap("base-a.rsprof")
    ra = report(args.bin, a, args.top)
    with open(os.path.join(args.out, "base-a.report.json"), "w", encoding="utf-8") as fh:
        json.dump(ra, fh, indent=1)
    print(format_summary(ui_summary(ra)))

    aa = None
    if args.aa or not args.against:
        b = cap("base-b.rsprof")
        aa = diff(args.bin, a, b, args.top)
        with open(os.path.join(args.out, "aa.diff.json"), "w", encoding="utf-8") as fh:
            json.dump(aa, fh, indent=1)
        print("\n=== A/A: the same build against itself (this machine's noise floor) ===")
        print(format_verdict(ab_verdict(aa)))

    if args.against:
        d = diff(args.bin, args.against, a, args.top)
        with open(os.path.join(args.out, "ab.diff.json"), "w", encoding="utf-8") as fh:
            json.dump(d, fh, indent=1)
        print("\n=== A/B: the earlier capture against this one ===")
        print(format_verdict(ab_verdict(d, aa)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
