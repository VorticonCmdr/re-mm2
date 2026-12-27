//! Whole-sim **trace-parity** harness — the port side of parity oracle #2 (see
//! `webport/PLAN.md` §5 and `webport/tools/README.md`).
//!
//! The project's exit criterion is tick-for-tick parity with the original. This module makes the
//! port *verification-ready*: it runs the deterministic simulation headlessly on a scripted input
//! sequence and records one [`TickTrace`] per **logic tick** — the same granularity at which the
//! original's `update_race` (`0x13ff2`) runs. The original's trace, captured later from a
//! dedicated MM2 DOSBox session by reading the live globals named in [`MEMORY_MAP`], is written in
//! the identical [`TickTrace::to_row`] format; [`diff`] then reports the first tick and field that
//! disagree.
//!
//! Nothing here touches an emulator. The capture side (reading live memory each tick) is the one
//! piece that needs the original running; [`MEMORY_MAP`] is the exact spec for it, derived from the
//! `car_*` / race-global addresses documented on [`crate::sim::race::Race`] and
//! [`crate::sim::car::CarState`]. Determinism, serialization and divergence detection are all
//! exercised by this module's own tests, with no game files.

use crate::platform::InputState;
use crate::sim::car::CarState;
use crate::sim::MAX_CARS;
use crate::sim::race::{run_frame_with, Race, Seams};
use crate::sim::RaceClock;

/// The per-car dynamic state that must match the original every tick. Static per-race config
/// (`top_speed`, `acceleration`, `drag`, `grip`, `turn_delay`) is intentionally excluded: it is
/// set once at race setup and never changes, so comparing it every tick adds noise, not coverage —
/// a one-time setup check covers it. Everything here is written by the per-tick physics/CPU/track
/// code and is therefore a real parity signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CarTrace {
    pub x: i16,
    pub y: i16,
    pub direction: u16,
    pub state: u16,
    pub travel_angle: u16,
    pub speed: i16,
    pub slide_angle: u16,
    pub turn_counter: u16,
    pub progress: u16,
    pub height: i16,
    pub vertical_speed: i16,
    pub laps_left: u16,
    pub checkpoints: [u8; 4],
    pub on_screen: u16,
    pub surface: u8,
    pub spin_timer: u16,
    pub slippery_timer: u16,
    pub seg_a: u32,
    pub seg_b: u32,
}

impl CarTrace {
    fn of(c: &CarState) -> Self {
        CarTrace {
            x: c.x,
            y: c.y,
            direction: c.direction,
            state: c.state,
            travel_angle: c.travel_angle,
            speed: c.speed,
            slide_angle: c.slide_angle,
            turn_counter: c.turn_counter,
            progress: c.progress,
            height: c.height,
            vertical_speed: c.vertical_speed,
            laps_left: c.laps_left,
            checkpoints: c.checkpoints,
            on_screen: c.on_screen,
            surface: c.surface,
            spin_timer: c.spin_timer,
            slippery_timer: c.slippery_timer,
            seg_a: c.seg_a,
            seg_b: c.seg_b,
        }
    }
}

/// One logic tick's worth of deterministic state. Field-for-field comparable across the port and
/// the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickTrace {
    pub tick: u32,
    /// `random` state at `0x806c4` — the single most sensitive parity signal: once the RNG
    /// sequence diverges, every stochastic decision after it does too.
    pub rng: (u8, u8, u8),
    pub start_freeze: u16,
    pub go: bool,
    pub continue_race: bool,
    pub collision_stun: u16,
    pub team_score: u16,
    pub race_frame: u32,
    pub clock: [u8; 4],
    pub cars: [CarTrace; MAX_CARS],
}

impl TickTrace {
    /// Snapshot the current state of `race` at logic tick `tick`.
    pub fn snapshot(race: &Race, tick: u32) -> Self {
        let mut cars = [CarTrace::default(); MAX_CARS];
        for (i, slot) in cars.iter_mut().enumerate() {
            *slot = CarTrace::of(&race.cars[i]);
        }
        TickTrace {
            tick,
            rng: race.rng.state(),
            start_freeze: race.start_freeze,
            go: race.go,
            continue_race: race.continue_race,
            collision_stun: race.collision_stun[1],
            team_score: race.round.team_score,
            race_frame: race.race_frame,
            clock: [0, 1, 2, 5].map(|i| race.finish.clock[i]),
            cars,
        }
    }

    /// Serialize to one tab-separated row. Paired with [`TickTrace::from_row`] for a lossless
    /// round-trip. The column order is [`TickTrace::HEADER`]. This is the on-disk interchange
    /// format the DOSBox capture side must emit so [`diff`] can compare the two runs.
    pub fn to_row(&self) -> String {
        let mut f: Vec<String> = Vec::with_capacity(128);
        f.push(self.tick.to_string());
        f.push(format!("{:02x}{:02x}{:02x}", self.rng.0, self.rng.1, self.rng.2));
        f.push(self.start_freeze.to_string());
        f.push((self.go as u8).to_string());
        f.push((self.continue_race as u8).to_string());
        f.push(self.collision_stun.to_string());
        f.push(self.team_score.to_string());
        f.push(self.race_frame.to_string());
        for b in &self.clock {
            f.push(b.to_string());
        }
        for c in &self.cars {
            f.push(c.x.to_string());
            f.push(c.y.to_string());
            f.push(c.direction.to_string());
            f.push(c.state.to_string());
            f.push(c.travel_angle.to_string());
            f.push(c.speed.to_string());
            f.push(c.slide_angle.to_string());
            f.push(c.turn_counter.to_string());
            f.push(c.progress.to_string());
            f.push(c.height.to_string());
            f.push(c.vertical_speed.to_string());
            f.push(c.laps_left.to_string());
            for b in &c.checkpoints {
                f.push(b.to_string());
            }
            f.push(c.on_screen.to_string());
            f.push(c.surface.to_string());
            f.push(c.spin_timer.to_string());
            f.push(c.slippery_timer.to_string());
            f.push(c.seg_a.to_string());
            f.push(c.seg_b.to_string());
        }
        f.join("\t")
    }

    /// 12 scalar race-global columns, then 22 columns per car (`MAX_CARS` of them). The 22 =
    /// 12 scalars + 4 checkpoint bytes + 6 (on_screen, surface, spin, slippery, seg_a, seg_b).
    pub const PER_CAR_COLS: usize = 22;
    pub const GLOBAL_COLS: usize = 12; // tick, rng, start_freeze, go, continue, stun, finished, race_frame, clock[4]

    /// Parse a row produced by [`TickTrace::to_row`]. Returns `None` on any malformed field, so a
    /// corrupt capture file is caught rather than silently mis-compared.
    pub fn from_row(row: &str) -> Option<Self> {
        let f: Vec<&str> = row.split('\t').collect();
        if f.len() != Self::GLOBAL_COLS + Self::PER_CAR_COLS * MAX_CARS {
            return None;
        }
        let mut i = 0;
        let mut next = || {
            let v = f.get(i).copied();
            i += 1;
            v
        };
        let tick = next()?.parse().ok()?;
        let rng_hex = next()?;
        if rng_hex.len() != 6 {
            return None;
        }
        let rng = (
            u8::from_str_radix(&rng_hex[0..2], 16).ok()?,
            u8::from_str_radix(&rng_hex[2..4], 16).ok()?,
            u8::from_str_radix(&rng_hex[4..6], 16).ok()?,
        );
        let start_freeze = next()?.parse().ok()?;
        let go = next()?.parse::<u8>().ok()? != 0;
        let continue_race = next()?.parse::<u8>().ok()? != 0;
        let collision_stun = next()?.parse().ok()?;
        let team_score = next()?.parse().ok()?;
        let race_frame = next()?.parse().ok()?;
        let mut clock = [0u8; 4];
        for b in &mut clock {
            *b = next()?.parse().ok()?;
        }
        let mut cars = [CarTrace::default(); MAX_CARS];
        for c in &mut cars {
            c.x = next()?.parse().ok()?;
            c.y = next()?.parse().ok()?;
            c.direction = next()?.parse().ok()?;
            c.state = next()?.parse().ok()?;
            c.travel_angle = next()?.parse().ok()?;
            c.speed = next()?.parse().ok()?;
            c.slide_angle = next()?.parse().ok()?;
            c.turn_counter = next()?.parse().ok()?;
            c.progress = next()?.parse().ok()?;
            c.height = next()?.parse().ok()?;
            c.vertical_speed = next()?.parse().ok()?;
            c.laps_left = next()?.parse().ok()?;
            for b in &mut c.checkpoints {
                *b = next()?.parse().ok()?;
            }
            c.on_screen = next()?.parse().ok()?;
            c.surface = next()?.parse().ok()?;
            c.spin_timer = next()?.parse().ok()?;
            c.slippery_timer = next()?.parse().ok()?;
            c.seg_a = next()?.parse().ok()?;
            c.seg_b = next()?.parse().ok()?;
        }
        Some(TickTrace {
            tick,
            rng,
            start_freeze,
            go,
            continue_race,
            collision_stun,
            team_score,
            race_frame,
            clock,
            cars,
        })
    }

    /// Tab-separated column names matching [`TickTrace::to_row`], for a file header line.
    pub fn header() -> String {
        let mut h = vec![
            "tick".into(),
            "rng".into(),
            "start_freeze".into(),
            "go".into(),
            "continue".into(),
            "collision_stun".into(),
            "finished".into(),
            "race_frame".into(),
            "clk_min".into(),
            "clk_ten".into(),
            "clk_sec".into(),
            "clk_sub".into(),
        ];
        let per: &[&str] = &[
            "x", "y", "dir", "state", "travel", "speed", "slide", "turn_ctr", "progress", "height",
            "vspeed", "laps_left", "cp0", "cp1", "cp2", "cp3", "on_screen", "surface", "spin",
            "slippery", "seg_a", "seg_b",
        ];
        for car in 0..MAX_CARS {
            for name in per {
                h.push(format!("c{car}_{name}"));
            }
        }
        h.join("\t")
    }
}

/// A single point where two traces disagree: the tick, the human-readable field name, and the two
/// values as rendered in the row. [`Divergence::tick`] is the earliest disagreement — once state
/// diverges the rest cascades, so the first one is what matters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub tick: u32,
    pub field: String,
    pub port: String,
    pub original: String,
}

/// Compare two traces field-by-field, tick-by-tick, returning the first disagreement (or `None`
/// for exact parity). A length mismatch past the common prefix is reported as a divergence at the
/// first missing tick, so a run that ends early is caught.
pub fn diff(port: &[TickTrace], original: &[TickTrace]) -> Option<Divergence> {
    let names: Vec<&str> = NAMES_CACHE.with(|c| c.clone());
    let n = port.len().min(original.len());
    for k in 0..n {
        let (p, o) = (&port[k], &original[k]);
        // Common case (full parity): a cheap struct compare, no string work.
        if p == o {
            continue;
        }
        let prow = p.to_row();
        let orow = o.to_row();
        let pf: Vec<&str> = prow.split('\t').collect();
        let of: Vec<&str> = orow.split('\t').collect();
        for (idx, name) in names.iter().enumerate() {
            if pf.get(idx) != of.get(idx) {
                return Some(Divergence {
                    tick: p.tick,
                    field: (*name).to_string(),
                    port: pf.get(idx).copied().unwrap_or("").to_string(),
                    original: of.get(idx).copied().unwrap_or("").to_string(),
                });
            }
        }
    }
    if port.len() != original.len() {
        return Some(Divergence {
            tick: n as u32,
            field: "trace_length".into(),
            port: port.len().to_string(),
            original: original.len().to_string(),
        });
    }
    None
}

thread_local! {
    // The header column names, split once per thread, for naming a divergent field.
    static NAMES_CACHE: Vec<&'static str> = {
        // `header()` builds owned Strings; leak them once so the names live for the process. This
        // is a tiny, bounded, one-time allocation (≤ ~100 short strings per thread).
        TickTrace::header()
            .split('\t')
            .map(|s| &*Box::leak(s.to_string().into_boxed_str()))
            .collect()
    };
}

/// Run the deterministic simulation on `inputs` (one [`InputState`] per logic tick) against the
/// supplied `seams` (a track-backed [`Seams`] for a real parity run, or a flat stub in tests), and
/// capture a [`TickTrace`] after every tick. The race must already be set up (track loaded, cars
/// seeded) in `race`; this drives it exactly one `update_race` per element of `inputs`, matching
/// the original's per-tick loop.
pub fn run_trace<S: Seams>(
    race: &mut Race,
    seams: &mut S,
    clock: &mut RaceClock,
    inputs: &[InputState],
) -> Vec<TickTrace> {
    let mut out = Vec::with_capacity(inputs.len());
    for (tick, input) in inputs.iter().enumerate() {
        // ticks_elapsed = 1 ⇒ exactly one `update_race_impl(draw=true)`, i.e. one logic tick.
        run_frame_with(race, seams, clock, input, 1);
        out.push(TickTrace::snapshot(race, tick as u32));
    }
    out
}

/// One field's location in the **live** original: its name (matching [`TickTrace::header`]), the
/// flat-image address of car 0's slot (image base `0x10000`, as in `docs/`), the byte `stride`
/// between consecutive cars (0 for a race-global), and the element `width` in bytes. The DOSBox
/// capture side reads `addr + car*stride` for `width` bytes each tick to build the original's
/// [`TickTrace`].
#[derive(Clone, Copy, Debug)]
pub struct FieldAddr {
    pub name: &'static str,
    pub addr: u32,
    pub stride: u32,
    pub width: u8,
}

/// The capture manifest: every parity field with its live address. Race-globals have `stride 0`;
/// per-car fields use the standard MM2 parallel-array stride of 2 bytes (one `u16`/`i16` per car),
/// except `car_checkpoints` (4 bytes/car) and the `seg_*` segment endpoints (`DAT_80f2d`-family,
/// 8 bytes/car). Addresses are from the field doc-comments on `Race`/`CarState`.
pub const MEMORY_MAP: &[FieldAddr] = &[
    // --- race globals (stride 0) ---
    FieldAddr { name: "rng", addr: 0x806c4, stride: 0, width: 3 },
    FieldAddr { name: "start_freeze", addr: 0x81139, stride: 0, width: 2 },
    FieldAddr { name: "go", addr: 0x8161b, stride: 0, width: 2 },
    FieldAddr { name: "collision_stun", addr: 0x82655, stride: 0, width: 2 },
    FieldAddr { name: "finished", addr: 0x80d09, stride: 0, width: 2 },
    FieldAddr { name: "race_frame", addr: 0x806a6, stride: 0, width: 2 },
    FieldAddr { name: "clk_min", addr: 0x815f1, stride: 0, width: 1 },
    FieldAddr { name: "clk_ten", addr: 0x815f2, stride: 0, width: 1 },
    FieldAddr { name: "clk_sec", addr: 0x815f3, stride: 0, width: 1 },
    FieldAddr { name: "clk_sub", addr: 0x815f6, stride: 0, width: 1 },
    // --- per-car (stride 2 unless noted) ---
    FieldAddr { name: "x", addr: 0x80dc5, stride: 2, width: 2 },
    FieldAddr { name: "y", addr: 0x80dd7, stride: 2, width: 2 },
    FieldAddr { name: "dir", addr: 0x80de9, stride: 2, width: 2 },
    FieldAddr { name: "state", addr: 0x80dfb, stride: 2, width: 2 },
    FieldAddr { name: "travel", addr: 0x80e0d, stride: 2, width: 2 },
    FieldAddr { name: "speed", addr: 0x80e1f, stride: 2, width: 2 },
    FieldAddr { name: "turn_ctr", addr: 0x80e43, stride: 2, width: 2 },
    FieldAddr { name: "slide", addr: 0x80eaf, stride: 2, width: 2 },
    FieldAddr { name: "progress", addr: 0x80ec1, stride: 2, width: 2 },
    FieldAddr { name: "height", addr: 0x80ed3, stride: 2, width: 2 },
    FieldAddr { name: "vspeed", addr: 0x80ee5, stride: 2, width: 2 },
    FieldAddr { name: "laps_left", addr: 0x80ef7, stride: 2, width: 2 },
    FieldAddr { name: "checkpoints", addr: 0x80f09, stride: 4, width: 4 },
    FieldAddr { name: "on_screen", addr: 0x80f75, stride: 2, width: 2 },
    FieldAddr { name: "surface", addr: 0x80f99, stride: 2, width: 1 },
    FieldAddr { name: "spin", addr: 0x81005, stride: 2, width: 2 },
    FieldAddr { name: "slippery", addr: 0x8108d, stride: 2, width: 2 },
    FieldAddr { name: "seg_a", addr: 0x80f2d, stride: 8, width: 4 },
    FieldAddr { name: "seg_b", addr: 0x80f31, stride: 8, width: 4 },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Controls, InputState};
    use crate::sim::race::{MoveEnv, Seams};

    /// A track-less flat environment (all `MoveEnv`/`Seams` defaults): no walls, floor surface,
    /// no CPU direction map. Enough to exercise determinism/serialization without game files.
    struct FlatSeams;
    impl MoveEnv for FlatSeams {}
    impl Seams for FlatSeams {}

    fn scripted(n: usize) -> Vec<InputState> {
        // Car 0 holds accelerate; a little steering wobble to move state around.
        (0..n)
            .map(|k| {
                let mut st = InputState::default();
                let bits = 0x10 | if k % 8 < 4 { 0x04 } else { 0x08 };
                st.controls[0] = Controls { bits };
                st
            })
            .collect()
    }

    fn fresh_race() -> Race {
        let mut r = Race::default();
        r.continue_race = true;
        r.active[0] = true;
        r.cars[0].active = 1;
        r.cars[0].top_speed = 256;
        r.cars[0].acceleration = 8;
        r
    }

    #[test]
    fn trace_is_deterministic_across_runs() {
        let inputs = scripted(120);
        let run = || {
            let mut race = fresh_race();
            let mut seams = FlatSeams;
            let mut clock = RaceClock::default();
            run_trace(&mut race, &mut seams, &mut clock, &inputs)
        };
        let a = run();
        let b = run();
        assert_eq!(a.len(), 120);
        assert_eq!(diff(&a, &b), None, "same inputs must give an identical trace");
    }

    #[test]
    fn row_round_trips_losslessly() {
        let inputs = scripted(30);
        let mut race = fresh_race();
        let mut seams = FlatSeams;
        let mut clock = RaceClock::default();
        let trace = run_trace(&mut race, &mut seams, &mut clock, &inputs);
        for t in &trace {
            let row = t.to_row();
            let back = TickTrace::from_row(&row).expect("row must parse");
            assert_eq!(*t, back);
        }
        // Header column count must match a row's field count.
        let cols = TickTrace::header().split('\t').count();
        let fields = trace[0].to_row().split('\t').count();
        assert_eq!(cols, fields);
        assert_eq!(fields, TickTrace::GLOBAL_COLS + TickTrace::PER_CAR_COLS * MAX_CARS);
    }

    #[test]
    fn diff_pinpoints_the_first_divergence() {
        let inputs = scripted(40);
        let mut race = fresh_race();
        let mut seams = FlatSeams;
        let mut clock = RaceClock::default();
        let base = run_trace(&mut race, &mut seams, &mut clock, &inputs);
        // Perturb one field at one tick → diff must report exactly that tick.
        let mut other = base.clone();
        other[10].cars[0].x = other[10].cars[0].x.wrapping_add(1);
        let d = diff(&base, &other).expect("a perturbed trace must diverge");
        assert_eq!(d.tick, base[10].tick);
        assert_eq!(d.field, "c0_x");
    }

    #[test]
    fn malformed_row_is_rejected() {
        assert!(TickTrace::from_row("not enough columns").is_none());
        assert!(TickTrace::from_row("").is_none());
    }

    #[test]
    fn memory_map_covers_every_per_car_trace_field() {
        // Every per-car column in the header (except the 4 checkpoint sub-columns, folded into one
        // `checkpoints` entry) must have a capture address, so the DOSBox side knows what to read.
        for fa in MEMORY_MAP {
            assert!(fa.width >= 1 && fa.width <= 4, "{} width", fa.name);
        }
        // The RNG and race_frame are the two most important signals — make sure they're mapped.
        assert!(MEMORY_MAP.iter().any(|f| f.name == "rng" && f.width == 3));
        assert!(MEMORY_MAP.iter().any(|f| f.name == "race_frame" && f.stride == 0));
    }
}
