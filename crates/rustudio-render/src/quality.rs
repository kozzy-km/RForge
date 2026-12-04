//! Frame-time driven viewport quality: Studio's automatic graphics level as
//! observed on Windows, mapped to this renderer's passes.

const MAX_LEVEL: u8 = 21;
const START_LEVEL: u8 = 5;
const HISTORY: usize = 32;
// The Windows stepped profile is 34 ms through level 13, then
// ramps to the 19 ms endpoint at level 16.
const TARGET_MS: [f32; 21] = [
    34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 29., 24., 19., 19., 19., 19.,
    19., 19.,
];
/// G3 (docs/PERF_AUDIT.md): the same 21 levels aimed at **60 fps** instead of
/// Studio's Windows frame times. Studio's table lets levels 1-13 sit at 34 ms
/// (~29 fps), which is a deliberate trade on a desktop; on a phone it means
/// `Automatic` is *satisfied* at 50 fps and may even step up. Here every level
/// owes 16.7 ms, so the controller keeps trading detail until it gets there.
const TARGET_MS_60: [f32; 21] = [1000.0 / 60.0; 21];

/// Which frame times the automatic controller is aiming at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameTarget {
    /// Studio's own Windows profile: 34 ms through level 13, 19 ms at the top.
    /// The desktop default, kept bit-for-bit so the parity tests still describe
    /// Studio rather than us.
    Studio,
    /// 60 fps at every level. The Android default.
    Smooth60,
}

impl FrameTarget {
    /// The platform's default policy.
    pub fn for_platform() -> Self {
        if cfg!(target_os = "android") { Self::Smooth60 } else { Self::Studio }
    }

    fn table(self) -> &'static [f32; 21] {
        match self { Self::Studio => &TARGET_MS, Self::Smooth60 => &TARGET_MS_60 }
    }

    /// The floor under the upshift threshold. Studio's endpoint is 19 ms, so
    /// `19 * 0.8 = 15.2` is raised to 17.5 to leave room for the present; a
    /// 60 fps policy needs a floor below its own target instead, or it would
    /// climb back at 17.5 ms (57 fps) and undo the work.
    fn up_floor(self) -> f32 {
        match self { Self::Studio => 17.5, Self::Smooth60 => 13.0 }
    }

    /// Frame time that triggers the fast (5-frame) downshift. Studio uses a
    /// generous 60 ms; at 60 fps that would be 16 fps, far too late.
    fn fast_ms(self) -> f32 {
        match self { Self::Studio => 60.0, Self::Smooth60 => 33.0 }
    }
}

const DRAW_DISTANCE: [f32; 21] = [
    500., 800., 1200., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 2200., 3000.,
    4000., 6000., 10000., 100000., 100000., 100000., 100000.,
];
const SPRITE_QUALITY: [u8; 21] = [
    0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17,
];

#[derive(Clone, Copy, Debug)]
pub struct Profile(u8);

impl Profile {
    /// The profile of quality level `level` (1..=21).
    pub fn at(level: u8) -> Self {
        Self(level.clamp(1, MAX_LEVEL))
    }
    pub fn level(self) -> u8 {
        self.0
    }
    pub fn distance(self) -> f32 {
        DRAW_DISTANCE[usize::from(self.0 - 1)]
    }
    /// Small-part screen-size cull radius in viewport pixels.
    /// Studio 0.748: `max(0.05, low + (high - low) * min(level / 21, 1)) / 1080`
    /// where `0.05` is the floor clamp, `1.0` is the
    /// high-level pixel cutoff, and `low = 8.0` is the desktop profile override
    /// (`4.0` built-in default).
    pub fn lod_radius_pixels(self, height: u32) -> f32 {
        let cutoff = (8.0 + (1.0 - 8.0) * f32::from(self.0) / f32::from(MAX_LEVEL)).max(0.05);
        0.5 * cutoff * height as f32 / 1080.0
    }
    pub fn detail(self) -> f32 {
        match self.0 {
            1..=6 => 0.0,
            7..=14 => 1.0,
            _ => 2.0,
        }
    }
    pub fn samples(self) -> u32 {
        if cfg!(target_os = "android") {
            // Mobile tile-based GPUs (Mali/Adreno) stall heavily at 4x MSAA;
            // keep crisp 2x MSAA at top levels without frame-time spikes.
            match self.0 {
                1..=18 => 1,
                _ => 2,
            }
        } else {
            match self.0 {
                1..=16 => 1,
                17 => 2,
                _ => 4,
            }
        }
    }
    pub fn ssao(self) -> bool {
        self.0 >= 20
    }
    pub fn shadow_tile_divisor(self) -> u32 {
        if cfg!(target_os = "android") {
            match self.0 {
                1..=3 => 0,
                4..=7 => 4,
                8..=15 => 2,
                _ => 1,
            }
        } else {
            match self.0 {
                1..=3 => 0,
                4..=5 => 4,
                6..=13 => 2,
                _ => 1,
            }
        }
    }
    pub fn grass(self) -> usize {
        // (weak-GPU mode: off below level 4, where sun shadows start)
        if self.0 <= 3 && rustudio_core::rustudio_settings::weak_gpu() {
            2
        } else if self.0 <= 6 {
            1
        } else {
            0
        }
    }
    pub fn bloom(self) -> bool {
        self.0 >= 6
    }
    /// Studio post-FX quality tier:
    /// L1..7 = 0, L8..11 = 1, L12..15 = 2, L16..21 = 3.
    pub fn post_fx_tier(self) -> u8 {
        match self.0 {
            1..=7 => 0,
            8..=11 => 1,
            12..=15 => 2,
            _ => 3,
        }
    }
    pub fn clouds(self) -> bool {
        self.0 > 10
    }
    pub fn depth_of_field(self) -> bool {
        self.post_fx_tier() >= 3
    }
    pub fn sun_rays(self) -> bool {
        self.post_fx_tier() >= 3
    }
    pub fn particle_budget(self) -> usize {
        let sprite = usize::from(SPRITE_QUALITY[usize::from(self.0 - 1)]);
        rustudio_core::mech::FX_PARTICLES_MAX * (sprite + 3) / 20
    }
}

struct History {
    data: [f32; HISTORY],
    count: usize,
    next: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            data: [0.0; HISTORY],
            count: 0,
            next: 0,
        }
    }
}

impl History {
    fn push(&mut self, value: f32) {
        self.data[self.next] = value;
        self.next = (self.next + 1) % HISTORY;
        self.count = (self.count + 1).min(HISTORY);
    }

    fn mean(&self) -> f32 {
        self.data[..self.count].iter().sum::<f32>() / self.count as f32
    }

    fn variance(&self) -> f32 {
        let average = self.mean();
        self.data[..self.count]
            .iter()
            .map(|value| (value - average).powi(2))
            .sum::<f32>()
            / self.count.saturating_sub(1).max(1) as f32
    }
}

pub struct Automatic {
    level: u8,
    target: FrameTarget,
    times: History,
    averages: History,
    render_times: History,
    up_delay: u16,
    down_delay: u16,
    over_budget: u8,
    backoff: u16,
    last_up: bool,
    step_hill: [f32; 21],
}

/// Weak-GPU mode's first level: the lowest, with HBAO, sun and light
/// shadows, clouds, depth of field, bloom and the scene probe off, and
/// (weak GPUs only) no grass, so the first frames stay far below a Windows
/// TDR (2 s) on an HD 4600 or WARP. Automatic raises it as frame times allow.
const WEAK_START_LEVEL: u8 = 1;

impl Default for Automatic {
    fn default() -> Self {
        Self::with_target(FrameTarget::for_platform())
    }
}

impl Automatic {
    /// The controller with an explicit frame-rate policy (tests, and a caller
    /// that wants Studio's Windows behaviour on a phone).
    pub fn with_target(target: FrameTarget) -> Self {
        Self {
            level: if rustudio_core::rustudio_settings::weak_gpu() { WEAK_START_LEVEL } else { START_LEVEL },
            target,
            times: History::default(),
            averages: History::default(),
            render_times: History::default(),
            up_delay: 100,
            down_delay: 100,
            over_budget: 0,
            backoff: 1,
            last_up: false,
            step_hill: [1.0; 21],
        }
    }

    pub fn profile(&self) -> Profile {
        static FIXED: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();
        let fixed = FIXED.get_or_init(|| {
            std::env::var("RUSTUDIO_AUTO_QUALITY_LEVEL")
                .ok()?
                .parse::<u8>()
                .ok()
                .filter(|level| (1..=MAX_LEVEL).contains(level))
        });
        Profile(fixed.unwrap_or(self.level))
    }

    /// Feed the interval between consecutive rendered frames in milliseconds.
    /// An edit viewport can sleep until input arrives, so idle gaps must not
    /// become render-pressure samples.
    pub fn observe(&mut self, ms: f32, render_ms: Option<f32>) {
        if !ms.is_finite() || !(0.1..=500.0).contains(&ms) {
            self.times = History::default();
            self.averages = History::default();
            self.render_times = History::default();
            self.over_budget = 0;
            return;
        }
        self.times.push(ms);
        self.render_times.push(render_ms.unwrap_or(ms));
        self.up_delay = self.up_delay.saturating_sub(1);
        self.down_delay = self.down_delay.saturating_sub(1);

        let average = self.times.mean();
        self.averages.push(average);
        let row = usize::from(self.level - 1);
        let targets = self.target.table();
        let render_average = self.render_times.mean();
        let render_bound = render_average > average * 0.625;
        if self.level > 1 && average > self.target.fast_ms() && render_bound {
            self.over_budget = self.over_budget.saturating_add(1);
            if self.over_budget == 5 {
                self.step(false, true);
                return;
            }
        } else {
            self.over_budget = 0;
        }
        if self.times.count < HISTORY
            || (self.down_delay != 0 && self.up_delay != 0)
            || self.averages.variance() > 5.0
        {
            return;
        }
        if self.down_delay == 0
            && self.level > 1
            && average > targets[row] + 2.0
            && render_bound
        {
            self.step(false, false);
        } else if self.up_delay == 0
            && self.level < MAX_LEVEL
            && render_average
                < (targets[row + 1] * 0.8 - self.step_hill[row + 1]).max(self.target.up_floor())
        {
            self.step(true, false);
        }
    }

    fn step(&mut self, up: bool, fast: bool) {
        let previous = self.level;
        if std::env::var_os("RUSTUDIO_QUALITY_TRACE").is_some() {
            let next = if up { self.level + 1 } else { self.level - 1 };
            eprintln!(
                "render quality {} -> {next} (frame {:.2} ms, render {:.2} ms, fast={fast})",
                self.level, self.times.mean(), self.render_times.mean(),
            );
        }
        self.level = if up { self.level + 1 } else { self.level - 1 };
        self.times = History::default();
        self.averages = History::default();
        self.render_times = History::default();
        self.over_budget = 0;
        self.down_delay = 100;
        self.up_delay = if up { 150 } else { 150 * self.backoff };
        if self.level > 1 {
            if up == self.last_up || self.backoff >= 10 {
                self.backoff = self.backoff.saturating_sub(1).max(1);
            } else {
                if !up {
                    let hill = &mut self.step_hill[usize::from(previous - 1)];
                    *hill = (*hill + if fast { 0.5 } else { 1.0 }).min(8.0);
                }
                self.backoff += 1;
            }
        }
        self.last_up = up;
    }
}

// ------------------------------------------------------- adaptive 3D resolution (G2)

/// The frame rate the resolution governor aims at: 60 fps, the person's target.
const RES_TARGET_MS: f32 = 1000.0 / 60.0;
/// Above this the 3D target costs too much (a 4 % band over the target).
const RES_OVER_MS: f32 = RES_TARGET_MS * 1.04;
/// Below this there is real headroom to hand pixels back (22 % under it). The
/// gap between the two is the dead band: a frame time inside it changes nothing.
const RES_UNDER_MS: f32 = RES_TARGET_MS * 0.78;
/// Linear-scale floor on a capable GPU. 0.5 is four times fewer pixels; past
/// that the preview, not the frame rate, is what suffers, so the governor stops
/// and leaves the rest to the detail profile above.
const RES_MIN: f32 = 0.5;
/// H2: the floor on a **weak** GPU — the class `GpuCaps::weak_reason` already
/// identifies (software adapter, OpenGL ES backend, PowerVR, pre-Skylake Intel,
/// downlevel limits). 0.35 is the same floor the PowerVR pixel cap has always
/// used, so it is not a new guess.
///
/// "As little as possible, but enough": the governor steps down 8 % at a time
/// and only keeps going while the frame is still over target, so a weak device
/// that reaches 60 fps at 0.6 never comes near this. The deeper floor is
/// headroom that is only spent when the shallow one proved insufficient.
const RES_MIN_WEAK: f32 = 0.35;
const RES_MAX: f32 = 1.0;
/// Multiplicative steps: shrink faster than grow, so a dip is caught quickly
/// and the climb back cannot oscillate against it.
const RES_DOWN_STEP: f32 = 0.92;
const RES_UP_STEP: f32 = 1.04;
/// Frames ignored after a change or a resize: `ensure_target` reallocates the
/// scene textures and bind groups, and those first frames measure the
/// reallocation, not the workload.
const RES_SETTLE: u16 = 45;
/// Sustained over-target frames before shrinking (~0.3 s at 60 fps).
const RES_OVER_FRAMES: u16 = 20;
/// Sustained frames with headroom before growing back (~2.5 s). Deliberately
/// much longer than the shrink: giving pixels back is the risky direction.
const RES_UNDER_FRAMES: u16 = 150;
/// Below this many pixels there is nothing worth reclaiming.
const RES_MIN_PX: u32 = 200_000;

/// Trades **pixels** for frame time, where `Automatic` above trades **detail**.
///
/// ## Why a second governor
///
/// `Automatic` follows Studio's Windows profile, whose target is 34 ms (about
/// 29 fps) through level 13. On a phone that is not the goal, and it is not the
/// knob that matters: minimizing the panels does not change the scene, it
/// changes the pixel count. Measured on an Adreno 619 (Moto G85 5G), the same
/// empty place ran **120 fps at ~0.43 Mpx** with Explorer and Properties docked
/// and **50 fps at ~1.54 Mpx** with them minimized — 3.6x the pixels for 2.4x
/// the frame time. A linear fit of those two points is ~3.8 ms fixed plus
/// ~10.5 ms per Mpx, which puts 60 fps at ~1.23 Mpx: a **9 % linear** reduction,
/// not a blurry one.
///
/// ## What it will not do
///
/// - It never exceeds the user's own *3D resolution* setting: that is a ceiling,
///   this is a multiplier under it.
/// - It only scales the 3D target. egui text, the ribbon and every panel stay at
///   the display's native resolution.
/// - It only acts on a **render-bound** frame. A CPU-bound one (Luau, physics, a
///   huge Explorer) would just get blurrier for nothing.
/// - A device that already holds the target at native resolution never moves off
///   1.0, so nothing is taken away from hardware that does not need it.
/// - Idle gaps, cached-texture frames and the frames right after a resize are
///   not samples: an edit viewport that slept until input arrived is not under
///   pressure.
pub struct AdaptiveScale {
    enabled: bool,
    /// How far this device is allowed to go (see `RES_MIN` / `RES_MIN_WEAK`).
    floor: f32,
    factor: f32,
    times: History,
    render_times: History,
    settle: u16,
    over: u16,
    under: u16,
    /// Pixel count of the target the samples describe.
    px: u32,
}

impl Default for AdaptiveScale {
    fn default() -> Self {
        Self::new(rustudio_core::rustudio_settings::adaptive_resolution())
    }
}

impl AdaptiveScale {
    pub fn new(enabled: bool) -> Self {
        Self::with_floor(enabled, RES_MIN)
    }

    /// The governor with an explicit floor, so a weak device can be given the
    /// deeper one without the caller knowing the constants.
    pub fn with_floor(enabled: bool, floor: f32) -> Self {
        Self {
            enabled,
            floor: floor.clamp(RES_MIN_WEAK, RES_MAX),
            factor: RES_MAX,
            times: History::default(),
            render_times: History::default(),
            settle: 0,
            over: 0,
            under: 0,
            px: 0,
        }
    }

    /// The multiplier to apply to the 3D render scale (`RES_MIN..=1.0`).
    pub fn factor(&self) -> f32 {
        self.factor
    }

    /// Whether the governor is on. The caller uses it to ask for the scene's GPU
    /// span, which is the evidence that a slow frame is render-bound.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The floor in force, for the profiler and the overlay.
    pub fn floor(&self) -> f32 {
        self.floor
    }

    /// H2: the device class changed (weak-GPU mode is decided once the adapter
    /// is known, and `RUSTUDIO_LOWEND` can override it). Widening the floor
    /// changes nothing immediately; narrowing it hands pixels back at once.
    pub fn set_weak_gpu(&mut self, weak: bool) {
        let floor = if weak { RES_MIN_WEAK } else { RES_MIN };
        if (self.floor - floor).abs() > 1e-6 {
            self.floor = floor;
            if self.factor < floor {
                self.factor = floor;
                self.reset_window();
            }
        }
    }

    /// The user's setting changed. Turning it off hands every pixel back at once.
    pub fn set_enabled(&mut self, on: bool) {
        if self.enabled != on {
            self.enabled = on;
            self.factor = RES_MAX;
            self.px = 0;
            self.reset_window();
        }
    }

    /// Feed one rendered frame.
    ///
    /// - `frame_ms`: interval between consecutive rendered frames.
    /// - `render_ms`: the scene's own CPU/GPU cost, `None` when unknown.
    /// - `px`: pixels of the target that produced this frame.
    /// - `representative`: false for a frame that reused a cached scene texture
    ///   or drew at a held size mid-animation — it did not render the world.
    pub fn observe(&mut self, frame_ms: f32, render_ms: Option<f32>, px: u32, representative: bool) {
        if !self.enabled {
            self.factor = RES_MAX;
            return;
        }
        // A different target size (panels minimized, window resized, or our own
        // last step took effect) describes a different workload: start over.
        if px != self.px {
            self.px = px;
            self.reset_window();
            return;
        }
        if !representative || !frame_ms.is_finite() || !(0.1..=500.0).contains(&frame_ms) {
            return;
        }
        if self.settle > 0 {
            self.settle -= 1;
            return;
        }
        self.times.push(frame_ms);
        self.render_times.push(render_ms.unwrap_or(frame_ms));
        if self.times.count < HISTORY {
            return;
        }
        let mean = self.times.mean();
        let render_mean = self.render_times.mean();
        let render_bound = render_mean > mean * 0.625;
        if mean > RES_OVER_MS && render_bound {
            self.under = 0;
            self.over = self.over.saturating_add(1);
            if self.over >= RES_OVER_FRAMES && self.factor > self.floor && self.px >= RES_MIN_PX {
                self.step(self.factor * RES_DOWN_STEP);
            }
        } else if mean < RES_UNDER_MS {
            self.over = 0;
            self.under = self.under.saturating_add(1);
            if self.under >= RES_UNDER_FRAMES && self.factor < RES_MAX {
                self.step(self.factor * RES_UP_STEP);
            }
        } else {
            // Inside the dead band: neither direction has evidence.
            self.over = 0;
            self.under = 0;
        }
    }

    fn step(&mut self, next: f32) {
        self.factor = next.clamp(self.floor, RES_MAX);
        self.reset_window();
    }

    fn reset_window(&mut self) {
        self.times = History::default();
        self.render_times = History::default();
        self.over = 0;
        self.under = 0;
        self.settle = RES_SETTLE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_backoff_and_slow_recovery() {
        let mut automatic = Automatic::default();
        for _ in 0..5 {
            automatic.observe(80.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL - 1);
        for _ in 0..149 {
            automatic.observe(16.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL - 1);
        automatic.observe(16.0, None);
        assert_eq!(automatic.level, START_LEVEL);
    }

    #[test]
    fn non_render_work_does_not_trigger_a_normal_downshift() {
        let mut automatic = Automatic::default();
        for _ in 0..100 {
            automatic.observe(50.0, Some(12.0));
        }
        assert_ne!(automatic.level, START_LEVEL - 1);
    }

    #[test]
    fn sustained_non_render_work_does_not_trigger_fast_backoff() {
        let mut automatic = Automatic::default();
        for _ in 0..32 {
            automatic.observe(90.0, Some(14.0));
        }
        assert_eq!(automatic.level, START_LEVEL);
    }

    #[test]
    fn a_long_idle_gap_does_not_lower_quality() {
        let mut automatic = Automatic::default();
        for _ in 0..200 {
            automatic.observe(1000.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL);
    }

    #[test]
    fn lower_levels_reduce_draw_distance_and_optional_passes() {
        assert_eq!(Profile(1).distance(), 500.0);
        assert!(!Profile(1).ssao());
        assert!(!Profile(1).clouds());
        assert_eq!(Profile(21).distance(), 100000.0);
        assert!(Profile(21).ssao());
        assert_eq!(
            Profile(21).particle_budget(),
            rustudio_core::mech::FX_PARTICLES_MAX
        );
    }

    #[test]
    fn small_part_cull_cutoff_matches_studio_endpoints() {
        // At 1080p, diameter cutoff interpolates linearly from 8.0 px (L0) to
        // 1.0 px (L21), with radius = half diameter.
        assert!((Profile::at(21).lod_radius_pixels(1080) - 0.5).abs() < 1e-5);
        assert!((Profile::at(8).lod_radius_pixels(1080) - (0.5 * (8.0 - 7.0 * 8.0 / 21.0))).abs() < 1e-5);
        assert!((Profile::at(1).lod_radius_pixels(1080) - (0.5 * (8.0 - 7.0 / 21.0))).abs() < 1e-5);
    }

    #[test]
    fn post_fx_tier_and_cutoffs_match_studio() {
        assert_eq!(Profile::at(1).post_fx_tier(), 0);
        assert_eq!(Profile::at(7).post_fx_tier(), 0);
        assert_eq!(Profile::at(8).post_fx_tier(), 1);
        assert_eq!(Profile::at(11).post_fx_tier(), 1);
        assert_eq!(Profile::at(12).post_fx_tier(), 2);
        assert_eq!(Profile::at(15).post_fx_tier(), 2);
        assert_eq!(Profile::at(16).post_fx_tier(), 3);
        assert_eq!(Profile::at(21).post_fx_tier(), 3);
        assert!(!Profile::at(5).bloom());
        assert!(Profile::at(6).bloom());
        assert!(!Profile::at(15).depth_of_field());
        assert!(Profile::at(16).depth_of_field());
        assert!(!Profile::at(15).sun_rays());
        assert!(Profile::at(16).sun_rays());
    }

    #[test]
    fn default_starts_at_normal_level_without_weak_gpu() {
        let automatic = Automatic::default();
        assert_eq!(automatic.level, START_LEVEL);
    }

    #[test]
    fn tiny_fluctuations_within_hysteresis_deadband_do_not_thrash() {
        let mut automatic = Automatic::default();
        // At START_LEVEL (5), TARGET_MS is 34 ms: downshift needs > 36 ms,
        // upshift needs < 34 * 0.8 - 1.0 = 26.2 ms. Fluctuations between
        // 28 ms and 35.5 ms must never step up or down.
        for i in 0..400 {
            let ms = if i % 2 == 0 { 28.0 } else { 35.5 };
            automatic.observe(ms, None);
        }
        assert_eq!(automatic.level, START_LEVEL);
    }

    #[test]
    fn cooldown_prevents_immediate_repeated_steps() {
        let mut automatic = Automatic::default();
        // Trigger a normal downshift after the initial 100-frame down_delay.
        for _ in 0..100 {
            automatic.observe(45.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL - 1);
        // Immediately continuing at 45 ms must wait the full 100-frame down_delay.
        for _ in 0..99 {
            automatic.observe(45.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL - 1);
        automatic.observe(45.0, None);
        assert_eq!(automatic.level, START_LEVEL - 2);
    }

    #[test]
    fn oscillation_increases_backoff_and_step_hill() {
        let mut automatic = Automatic::default();
        // Step up once after the initial 100-frame up_delay.
        for _ in 0..100 {
            automatic.observe(16.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL + 1);
        assert!(automatic.last_up);
        let initial_backoff = automatic.backoff;
        let initial_hill = automatic.step_hill[usize::from(START_LEVEL)];

        // Immediately push over budget to step back down after down_delay (100 frames).
        for _ in 0..100 {
            automatic.observe(45.0, None);
        }
        assert_eq!(automatic.level, START_LEVEL);
        assert!(automatic.backoff > initial_backoff);
        assert!(automatic.step_hill[usize::from(START_LEVEL)] > initial_hill);

        // Wait the normal 150-frame up_delay: with backoff > 1, we must NOT have stepped up yet
        // (up_delay was set using previous backoff, and after this oscillation the next downshift
        // will multiply up_delay further; verify step_hill also tightens the upshift threshold).
        let tightened_threshold = (TARGET_MS[usize::from(START_LEVEL)] * 0.8
            - automatic.step_hill[usize::from(START_LEVEL)])
        .max(17.5);
        // Feed frames just above the tightened threshold (but below the un-penalized threshold).
        for _ in 0..200 {
            automatic.observe(tightened_threshold + 0.3, None);
        }
        assert_eq!(automatic.level, START_LEVEL);
    }

    // ---------------------------------------------- adaptive resolution (G2)

    /// The two measured points from the Moto G85 5G / Adreno 619 screenshots:
    /// Explorer + Properties docked vs minimized, same empty place.
    const PX_SMALL: u32 = 430_000;
    const PX_LARGE: u32 = 1_540_000;

    /// Feed `n` identical frames and return how many it took for the factor to
    /// move at all (`None` if it never did).
    fn frames_until_change(g: &mut AdaptiveScale, ms: f32, render: f32, px: u32, n: usize) -> Option<usize> {
        let start = g.factor();
        for i in 1..=n {
            g.observe(ms, Some(render), px, true);
            if (g.factor() - start).abs() > 1e-6 {
                return Some(i);
            }
        }
        None
    }

    #[test]
    fn resolution_bands_are_ordered_and_the_floor_keeps_half_the_scale() {
        assert!(RES_UNDER_MS < RES_TARGET_MS && RES_TARGET_MS < RES_OVER_MS);
        assert!(RES_MIN < RES_MAX && RES_MIN >= 0.5);
        assert!(RES_DOWN_STEP < 1.0 && RES_UP_STEP > 1.0);
        // Growing back must need more evidence than shrinking.
        assert!(RES_UNDER_FRAMES > RES_OVER_FRAMES);
    }

    #[test]
    fn a_viewport_that_already_holds_sixty_stays_at_native_resolution() {
        let mut g = AdaptiveScale::new(true);
        // The small-viewport case: 120 fps. Nothing may be taken away.
        for _ in 0..2000 {
            g.observe(8.3, Some(7.0), PX_SMALL, true);
        }
        assert_eq!(g.factor(), RES_MAX);
        // And a device that holds 60 fps at the *large* size keeps native too.
        let mut g = AdaptiveScale::new(true);
        for _ in 0..2000 {
            g.observe(16.0, Some(15.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX, "16 ms is inside the dead band: no quality loss");
    }

    #[test]
    fn the_measured_fifty_fps_viewport_shrinks_and_stops_above_the_floor() {
        let mut g = AdaptiveScale::new(true);
        // 20 ms = the 50 fps of the maximized viewport, render-bound.
        assert!(frames_until_change(&mut g, 20.0, 18.0, PX_LARGE, 400).is_some());
        assert!(g.factor() < RES_MAX);
        assert!(g.factor() >= RES_MIN);
        // One step is a 9 %-ish linear reduction, which the linear fit of the
        // two measurements puts right at the 60 fps point.
        assert!(g.factor() > 0.85, "one step should be mild, got {}", g.factor());
    }

    #[test]
    fn a_cpu_bound_frame_is_not_answered_with_fewer_pixels() {
        let mut g = AdaptiveScale::new(true);
        // 40 ms frame but only 6 ms of scene: Luau or physics is the cost.
        for _ in 0..2000 {
            g.observe(40.0, Some(6.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX, "blurring the viewport cannot fix a CPU-bound frame");
    }

    /// The trap this governor had to be written around: in Edit the app sleeps
    /// up to 300 ms between frames when nothing is pending (src/app.rs
    /// `finish_frame`), so a long interval alone is not pressure. The scene cost
    /// is what separates an idle viewport from a struggling one.
    #[test]
    fn an_idle_edit_viewports_long_gaps_are_not_pressure() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..3000 {
            g.observe(300.0, Some(4.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX, "3 fps of *idle* is not 3 fps of rendering");
        // Mixed: mostly idle with a few genuinely slow frames. Still no evidence.
        let mut g = AdaptiveScale::new(true);
        for i in 0..3000 {
            if i % 16 == 0 {
                g.observe(20.0, Some(18.0), PX_LARGE, true);
            } else {
                g.observe(300.0, Some(4.0), PX_LARGE, true);
            }
        }
        assert_eq!(g.factor(), RES_MAX);
    }

    #[test]
    fn headroom_hands_the_pixels_back() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..400 {
            g.observe(20.0, Some(18.0), PX_LARGE, true);
        }
        assert!(g.factor() < RES_MAX);
        // The scene got cheaper (or the panels came back): climb to native.
        for _ in 0..4000 {
            g.observe(8.3, Some(7.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX);
    }

    #[test]
    fn it_never_goes_below_the_floor_however_slow_the_frame() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..4000 {
            g.observe(100.0, Some(95.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MIN, "past the floor the detail profile is the knob, not pixels");
    }

    #[test]
    fn a_resize_restarts_the_evidence_instead_of_reacting_to_the_old_size() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..400 {
            g.observe(20.0, Some(18.0), PX_LARGE, true);
        }
        let shrunk = g.factor();
        assert!(shrunk < RES_MAX);
        // The panels came back: a new, much smaller target. The first frames
        // must not step again on the strength of the old samples.
        for _ in 0..60 {
            g.observe(20.0, Some(18.0), PX_SMALL, true);
        }
        assert_eq!(g.factor(), shrunk, "a new size needs its own evidence window");
    }

    #[test]
    fn cached_texture_idle_and_absurd_frames_are_not_samples() {
        let mut g = AdaptiveScale::new(true);
        g.observe(20.0, Some(18.0), PX_LARGE, true); // establishes px
        for _ in 0..3000 {
            // A UI-only animation frame reused the scene texture: not pressure.
            g.observe(90.0, Some(85.0), PX_LARGE, false);
        }
        assert_eq!(g.factor(), RES_MAX);
        for _ in 0..3000 {
            // An edit viewport that slept until input arrived.
            g.observe(900.0, Some(850.0), PX_LARGE, true);
            g.observe(0.0, Some(0.0), PX_LARGE, true);
            g.observe(f32::NAN, None, PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX);
    }

    #[test]
    fn the_dead_band_does_not_thrash() {
        let mut g = AdaptiveScale::new(true);
        // 14 ms and 17 ms straddle 60 fps but both sit inside the dead band.
        for i in 0..4000 {
            let ms = if i % 2 == 0 { 14.0 } else { 17.0 };
            g.observe(ms, Some(ms - 1.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX);
    }

    #[test]
    fn shrinking_reacts_faster_than_growing() {
        let mut down = AdaptiveScale::new(true);
        let to_shrink = frames_until_change(&mut down, 20.0, 18.0, PX_LARGE, 600)
            .expect("a sustained 50 fps must shrink");
        let mut up = AdaptiveScale::new(true);
        for _ in 0..400 {
            up.observe(20.0, Some(18.0), PX_LARGE, true);
        }
        assert!(up.factor() < RES_MAX);
        let to_grow = frames_until_change(&mut up, 8.3, 7.0, PX_LARGE, 2000)
            .expect("sustained headroom must hand pixels back");
        assert!(to_shrink < to_grow, "shrink {to_shrink} frames, grow {to_grow}");
    }

    #[test]
    fn turning_it_off_hands_every_pixel_back_at_once() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..400 {
            g.observe(20.0, Some(18.0), PX_LARGE, true);
        }
        assert!(g.factor() < RES_MAX);
        g.set_enabled(false);
        assert_eq!(g.factor(), RES_MAX);
        for _ in 0..2000 {
            g.observe(100.0, Some(95.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MAX, "off means native, whatever the frame time");
        g.set_enabled(true);
        assert!(frames_until_change(&mut g, 20.0, 18.0, PX_LARGE, 400).is_some());
    }

    #[test]
    fn a_tiny_target_is_left_alone() {
        let mut g = AdaptiveScale::new(true);
        for _ in 0..2000 {
            g.observe(30.0, Some(28.0), 120_000, true);
        }
        assert_eq!(g.factor(), RES_MAX, "below RES_MIN_PX there is nothing worth reclaiming");
    }


    // ------------------------------------- H2: floor by device class

    #[test]
    fn a_capable_gpu_keeps_the_shallow_floor() {
        let mut g = AdaptiveScale::new(true);
        assert_eq!(g.floor(), RES_MIN);
        for _ in 0..4000 {
            g.observe(100.0, Some(95.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MIN);
    }

    #[test]
    fn a_weak_gpu_may_go_deeper_but_only_as_far_as_it_needs() {
        let mut g = AdaptiveScale::new(true);
        g.set_weak_gpu(true);
        assert_eq!(g.floor(), RES_MIN_WEAK);
        // A weak device that reaches the target part-way down stops there: the
        // deeper floor is headroom, not a destination. Feed it 20 ms until the
        // first step, then let it hold 60 fps.
        assert!(frames_until_change(&mut g, 20.0, 18.0, PX_LARGE, 400).is_some());
        let settled = g.factor();
        for _ in 0..2000 {
            g.observe(16.0, Some(15.0), PX_LARGE, true);
        }
        assert!(g.factor() >= settled, "it must not keep sinking once the target is met");
        assert!(g.factor() > RES_MIN_WEAK, "0.92 is enough here; the floor is untouched");
        // Sustained failure does reach the deeper floor.
        for _ in 0..6000 {
            g.observe(100.0, Some(95.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MIN_WEAK);
    }

    #[test]
    fn leaving_weak_mode_hands_back_the_pixels_below_the_shallow_floor() {
        let mut g = AdaptiveScale::new(true);
        g.set_weak_gpu(true);
        for _ in 0..6000 {
            g.observe(100.0, Some(95.0), PX_LARGE, true);
        }
        assert_eq!(g.factor(), RES_MIN_WEAK);
        // RUSTUDIO_LOWEND=0, or a driver that turned out to be capable.
        g.set_weak_gpu(false);
        assert_eq!(g.floor(), RES_MIN);
        assert_eq!(g.factor(), RES_MIN, "never stay below the floor now in force");
    }

    #[test]
    fn the_weak_floor_matches_the_powervr_pixel_cap() {
        // Not a new guess: 0.35 is the clamp the PowerVR path in game_view.rs
        // has always used for its 600k-pixel cap.
        assert!((RES_MIN_WEAK - 0.35).abs() < 1e-6);
        assert!(RES_MIN_WEAK < RES_MIN);
    }

    // ------------------------------------- G3: a 60 fps frame-rate policy

    #[test]
    fn the_studio_policy_is_unchanged_and_the_mobile_one_aims_at_sixty() {
        assert_eq!(FrameTarget::Studio.table()[0], 34.0);
        assert_eq!(FrameTarget::Studio.table()[13], 29.0);
        assert_eq!(FrameTarget::Studio.up_floor(), 17.5);
        assert_eq!(FrameTarget::Studio.fast_ms(), 60.0);
        for t in FrameTarget::Smooth60.table() {
            assert!((*t - 1000.0 / 60.0).abs() < 1e-4);
        }
        // The upshift floor must sit *below* the target, or the controller
        // would climb back above its own goal.
        assert!(FrameTarget::Smooth60.up_floor() < 1000.0 / 60.0);
        assert!(FrameTarget::Smooth60.fast_ms() < FrameTarget::Studio.fast_ms());
        // The desktop default stays Studio, so the parity tests above describe
        // Studio rather than us.
        assert_eq!(FrameTarget::for_platform(), if cfg!(target_os = "android") {
            FrameTarget::Smooth60
        } else {
            FrameTarget::Studio
        });
    }

    /// The user's measured 50 fps: Studio's policy is content at 20 ms through
    /// level 13, the 60 fps policy is not.
    #[test]
    fn twenty_milliseconds_satisfies_studio_but_not_the_sixty_fps_policy() {
        let mut studio = Automatic::with_target(FrameTarget::Studio);
        let start = studio.level;
        for _ in 0..600 {
            studio.observe(20.0, Some(18.0));
        }
        assert!(studio.level >= start, "Studio's 34 ms target is happy at 50 fps");

        let mut smooth = Automatic::with_target(FrameTarget::Smooth60);
        let start = smooth.level;
        for _ in 0..600 {
            smooth.observe(20.0, Some(18.0));
        }
        assert!(smooth.level < start, "60 fps policy must trade detail at 50 fps");
    }

    #[test]
    fn the_sixty_fps_policy_stops_trading_once_it_holds_sixty() {
        let mut smooth = Automatic::with_target(FrameTarget::Smooth60);
        // Long enough to cost one level, short enough not to bottom out: this
        // test is about stopping, not about reaching the floor.
        for _ in 0..150 {
            smooth.observe(20.0, Some(18.0));
        }
        let settled = smooth.level;
        assert!(settled < START_LEVEL && settled > 1, "one step, got {settled}");
        for _ in 0..2000 {
            smooth.observe(16.0, Some(15.0));
        }
        assert_eq!(smooth.level, settled, "no further downshifts inside the target");
    }

    #[test]
    fn the_sixty_fps_policy_does_not_climb_back_above_its_own_target() {
        // 25 ms is over the 60 fps target but under the mobile fast threshold,
        // so this walks down the normal path and stops with levels left.
        let mut smooth = Automatic::with_target(FrameTarget::Smooth60);
        for _ in 0..150 {
            smooth.observe(25.0, Some(23.0));
        }
        let low = smooth.level;
        assert!(low > 1, "the scene must not be stripped bare for this test");
        // 17 ms is under Studio's 17.5 upshift floor but over the 60 fps target:
        // the mobile policy must not spend that as headroom.
        for _ in 0..2000 {
            smooth.observe(17.0, Some(17.0));
        }
        assert_eq!(smooth.level, low, "17 ms is 59 fps, not headroom for 60");

        // The same state under Studio's policy does climb, which is exactly the
        // behaviour that made 50 fps look acceptable on a phone.
        let mut studio = Automatic::with_target(FrameTarget::Studio);
        studio.level = low;
        for _ in 0..2000 {
            studio.observe(17.0, Some(17.0));
        }
        assert!(studio.level > low, "Studio spends 17 ms as headroom; we do not");
    }

    #[test]
    fn the_fast_downshift_arrives_sooner_on_the_sixty_fps_policy() {
        // 40 ms: over the mobile fast threshold (33), under Studio's (60).
        let mut smooth = Automatic::with_target(FrameTarget::Smooth60);
        let start = smooth.level;
        for _ in 0..5 {
            smooth.observe(40.0, Some(38.0));
        }
        assert!(smooth.level < start, "5 badly-over frames must step down at once");
        let mut studio = Automatic::with_target(FrameTarget::Studio);
        let start = studio.level;
        for _ in 0..5 {
            studio.observe(40.0, Some(38.0));
        }
        assert_eq!(studio.level, start, "Studio waits for its own 60 ms threshold");
    }

}
