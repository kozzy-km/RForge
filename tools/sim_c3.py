#!/usr/bin/env python3
"""C3: the adaptive atlas prewarm, replayed.

Models `gui_input::cache_check`'s prewarm decision and the pool's byte cost, at
the atlas sizes a phone actually reaches. The claim under test: a place that
never fills its atlas no longer holds the next doubling's textures.
"""
import math

MB = 1024 * 1024
MAX_PREWARM_TEXELS = 16 * 1024 * 1024
ATLAS_PREWARM_FILL = 0.55  # mech::ATLAS_PREWARM_FILL


def key_bytes(w, h, mips):
    total = 0
    for _ in range(max(1, mips)):
        total += max(1, w) * max(1, h) * 4
        if w == 1 and h == 1:
            break
        w = max(1, w // 2)
        h = max(1, h // 2)
    return total


def mip_levels(w, h):
    # Rust: 32 - max(w,h,1).leading_zeros() == bit_length for a u32.
    return max(w, h, 1).bit_length()


def font_atlas_key(w, h):
    return key_bytes(w, h, 1)


def mip_copy_key(w, h):
    return key_bytes(w, h, mip_levels(w, h))


def initial_atlas(width):
    h = max(32, min(width, (8 * 1024 * 1024) // max(1, width)))
    p = 1
    while p < h:
        p *= 2
    return width, min(p, width)


def want_next(width, height, fill):
    texels = width * height
    return (
        height > 0
        and height < width
        and texels <= MAX_PREWARM_TEXELS // 2
        and fill >= ATLAS_PREWARM_FILL
    )


def pool_bytes(width, height, fill, c3):
    """What the pool holds. `c3=False` is the old unconditional behaviour."""
    texels = width * height
    total = 0
    if 0 < texels <= MAX_PREWARM_TEXELS:
        total += mip_copy_key(width, height)  # prewarm_once, current size
    nxt = want_next(width, height, fill) if c3 else (
        height > 0 and height < width and texels <= MAX_PREWARM_TEXELS // 2
    )
    if nxt:
        total += font_atlas_key(width, height * 2)
        total += mip_copy_key(width, height * 2)
    return total


checks = []


def check(name, ok, detail=""):
    checks.append((name, ok, detail))


for width in (8192, 16384):
    w, h = initial_atlas(width)
    texels = w * h
    check(
        f"{width}: starts at 8M texels",
        abs(texels - 8 * 1024 * 1024) <= 1024 * 1024,
        f"{w}x{h} = {texels/2**20:.1f}M",
    )
    old = pool_bytes(w, h, 0.05, c3=False)
    new = pool_bytes(w, h, 0.05, c3=True)
    check(
        f"{width}: an empty atlas holds no speculative textures with C3",
        new == mip_copy_key(w, h),
        f"old {old/MB:.1f} MB -> new {new/MB:.1f} MB",
    )
    check(
        f"{width}: C3 saves the next doubling's textures",
        old - new == font_atlas_key(w, h * 2) + mip_copy_key(w, h * 2),
        f"saved {(old-new)/MB:.1f} MB",
    )
    check(
        f"{width}: the saving is ~149 MB",
        140 * MB <= old - new <= 160 * MB,
        f"{(old-new)/MB:.1f} MB",
    )
    # Once the atlas really is filling, the prewarm still happens.
    hot_old = pool_bytes(w, h, 0.80, c3=False)
    hot_new = pool_bytes(w, h, 0.80, c3=True)
    check(
        f"{width}: a filling atlas still prewarms (no new hitch)",
        hot_new == hot_old and hot_new > new,
        f"{hot_new/MB:.1f} MB",
    )
    # The threshold is below overflow, so the textures exist before they are needed.
    check(
        f"{width}: the gate opens well before the atlas runs out",
        ATLAS_PREWARM_FILL < 0.9,
        f"fill gate {ATLAS_PREWARM_FILL:.2f}",
    )

# A place that never doubles: the whole session's saving.
w, h = initial_atlas(8192)
saved = pool_bytes(w, h, 0.20, c3=False) - pool_bytes(w, h, 0.20, c3=True)
check("a place at 20% fill saves the speculation for the whole session", saved > 140 * MB, f"{saved/MB:.1f} MB")

# After a real doubling the current-size mip copy is still prepared.
w2, h2 = w, h * 2
check(
    "after a doubling the current mip copy is still prepared",
    pool_bytes(w2, h2, 0.10, c3=True) == mip_copy_key(w2, h2),
    f"{mip_copy_key(w2,h2)/MB:.1f} MB",
)
# Past the cap nothing is prewarmed at all (unchanged behaviour).
big_w, big_h = 8192, 4096
check(
    "past the texel cap nothing is prewarmed",
    pool_bytes(big_w, big_h, 0.99, c3=True) == 0,
    f"{big_w}x{big_h} = {big_w*big_h/2**20:.0f}M texels",
)

bad = [c for c in checks if not c[1]]
for name, ok, detail in checks:
    print(("ok   " if ok else "FAIL ") + name + (f"   [{detail}]" if detail else ""))
print(f"\n{len(checks)-len(bad)}/{len(checks)}")
raise SystemExit(1 if bad else 0)
