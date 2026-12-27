//! Falling platforms (tracks 0, 1, 5, 7), rain (0), wind (7), crumbling edges (25), and the small
//! changes of tracks 4 and 42.

use super::super::speech::Speech;
use super::{Cars, Ctx, MapPatch, SfxEvent, TrackSprite};

/// The screen position of a world position, or `None` if it is not on the screen.
fn on_screen(c: &Ctx, x: i16, y: i16) -> Option<(i16, i16)> {
    let (cam, map) = c.view?;
    let place = |pos: i16, cam: i16, size: i16| {
        let at = pos.wrapping_sub(cam);
        let at = if at < 0 { at.wrapping_add(size) } else { at };
        (at >= 0).then_some(at)
    };
    let (x, y) = (place(x, cam.x, map.map_width)?, place(y, cam.y, map.map_height)?);
    (y < 0x178 && x < 0x1c0).then_some((x, y))
}

fn queue(c: &mut Ctx, (x, y): (i16, i16), shape: u16, layer: u16) {
    c.state.sprites.push(TrackSprite { x, y, shape, layer, car: 0xffff });
}

// ── Falling platforms ──────────────────────────────────────────────────────────────────────
//
// Four words each: x, y, step of the fall (0 whole, 6 gone), shake counter.

/// Steps of a fall; at this one the platform is a hole.
const GONE: u16 = 6;

/// Surface codes `0x38..=0x3b` (`0x321b4`, and the same for cars 2 to 4 at `0x3259e`, `0x3285a`,
/// `0x32b25`): a car on platform `n` shakes it, or falls where it was.
pub fn car_on_platform(
    n: usize,
    vars: &mut [u16; 256],
    cars: &mut Cars,
    car: usize,
    track: u16,
    time_trial: bool,
    speech: &mut Speech,
    events: &mut Vec<SfxEvent>,
) {
    let (step, shake) = (n * 4 + 2, n * 4 + 3);
    if vars[step] == GONE {
        // 0x32195
        if !(0x12..=0x16).contains(&track) {
            speech.say(0x105, events);
        }
        if cars[car].state < 0x20 {
            cars[car].state = 0x20;
        }
    } else if !time_trial && vars[step] == 0 {
        // 0x3239d
        vars[shake] = vars[shake].wrapping_add(1);
        if cars[car].on_screen != 0 && track != 0x18 && vars[shake] == 1 {
            // mm2_fn 0x3245d  play_platform_shake_sound
            events.push(SfxEvent::PlaySfx(0x53));
        }
    }
}

/// One platform (`0x3a25e..0x3a2e6` and its copies).
fn platform(c: &mut Ctx, n: usize) {
    let at = n * 4;
    let (mut x, y) = (c.state.vars[at] as i16, c.state.vars[at + 1] as i16);
    let phase = c.race_frame as u16 & 3;
    match c.state.vars[at + 3] {
        0 => {}
        9 => {
            // mm2_fn 0x3a36f  play_platform_break_sound
            c.events.push(SfxEvent::PlaySfx(0x54));
            c.state.vars[at + 2] = 1;
            c.state.vars[at + 3] = 0;
        }
        shake => {
            if phase == 0 {
                c.state.vars[at + 3] = shake.wrapping_sub(1);
            }
            x = x.wrapping_add(phase as i16 - 1);
        }
    }
    let step = c.state.vars[at + 2];
    if step == GONE {
        return;
    }
    draw_platform(c, x, y, step);
    if step != 0 && phase == 0 {
        c.state.vars[at + 2] = step + 1;
    }
}

/// `draw_falling_platform` (`0x3a37b`): four quarters that move together as they fall. The offsets
/// are those of `platform_sprite_table` (`0x7cb34`).
fn draw_platform(c: &mut Ctx, x: i16, y: i16, step: u16) {
    let Some((mut x, mut y)) = on_screen(c, x, y.wrapping_sub(1)) else { return };
    let Some(&(edge, size)) = [(0, 24), (0, 24), (8, 16), (8, 16), (16, 8), (16, 8)].get(step as usize) else {
        return;
    };
    for (layer, (dx, dy)) in (0x10..).zip([(edge, edge), (size, 0), (-size, size), (size, 0)]) {
        x += dx;
        y += dy;
        queue(c, (x, y), 0x70 + step, layer);
    }
}

/// `falling_platforms_1_2` (`0x3a25e`): tracks 1 and 5.
pub fn two_platforms(c: &mut Ctx) {
    (0..2).for_each(|n| platform(c, n));
}

/// `0x3a148`: tracks 0 and 7.
pub fn four_platforms(c: &mut Ctx) {
    (0..4).for_each(|n| platform(c, n));
}

// ── Weather ────────────────────────────────────────────────────────────────────────────────

/// `track_treemap4_rain` (`0x3f57b`).
pub fn rain(c: &mut Ctx) {
    if c.race_frame & 0x1f == 0 {
        let r = c.rng.next_u8();
        if (r as i8) < 0x3c {
            c.events.push(SfxEvent::PlaySfx((r & 3) + 0x5b));
        }
    }
    for _ in 0..4 {
        let y = c.rng.next_u8() as i16 + 0x78;
        let x = c.rng.next_u8() as i16 * 2;
        queue(c, (x, y), 0x80, 0x10);
    }
}

/// `track_treemap3_wind` (`0x3f5eb`): wind, and four leaves blown across the screen. A leaf is four
/// words from `vars[16]` on: x, y, picture, layer.
pub fn wind(c: &mut Ctx) {
    if c.race_frame as u16 == 0x96 {
        c.speech.say(0x121, c.events);
    }
    if c.state.sound == 0 {
        c.events.push(SfxEvent::PlaySfx(0x64));
        c.state.sound = 1;
    }
    // The wind takes the channel of the second car's engine, whose pitch it changes. The original
    // means it to rise and fall, but the test (0x3f639) sees the flags of the call before: it rises
    // once and stays. The random number (0x3f66a) would turn it round.
    c.events.push(SfxEvent::Pitch { channel: 1, period: (c.state.wind_pitch - 0x64) as u16 });
    c.state.wind_pitch += 3;
    if c.state.wind_pitch > 0xc8 {
        c.state.wind_pitch -= 3;
    }
    c.rng.next_u8();
    c.state.wind = (0x18, 3);

    let stepped = c.view.map_or((0, 0), |(cam, _)| (cam.stepped_x, cam.stepped_y));
    for (at, left) in (16..).step_by(4).zip([4u16, 3, 2, 1]) {
        let x = (c.state.vars[at] as i16).wrapping_add((left >> 1) as i16 + 7).wrapping_add(stepped.0);
        let y = (c.state.vars[at + 1] as i16).wrapping_sub(1).wrapping_add(stepped.1);
        c.state.vars[at] = x as u16;
        c.state.vars[at + 1] = y as u16;
        let mut picture = c.state.vars[at + 2];
        if picture != 5 && picture != 6 && (c.race_frame as u16).wrapping_add(left) & 7 == 0 {
            picture = if picture == 4 { 0 } else { picture.wrapping_add(1) };
            c.state.vars[at + 2] = picture;
        }
        if x <= 0x1c0 {
            let layer = c.state.vars[at + 3];
            queue(c, (x, y), picture.wrapping_add(0x79), layer);
        } else if (c.rng.next_u8() as i8) < 5 {
            // 0x3f750: a new leaf at the left edge.
            c.state.vars[at] = 0;
            c.state.vars[at + 1] = c.rng.next_u8() as u16 * 2;
            c.state.vars[at + 3] = (c.rng.next_u8() as u16 & 3) + 0x10;
            let r = c.rng.next_u8() as u16;
            c.state.vars[at + 2] = if r < 0x40 { (r & 1) + 5 } else { 0 };
        }
    }
}

// ── Track 4 ────────────────────────────────────────────────────────────────────────────────

/// `track_dining1_lap_changes` (`0x3a823`): in the last two laps some tiles of the map change.
/// The original also has a table for the last lap (`0x7cbf4`), but the test for it (`0x3a879`) can
/// never succeed.
pub fn dining1_lap_changes(c: &mut Ctx) {
    if c.time_trial {
        return;
    }
    let first = (0..3).find(|&n| c.cars[n].progress & 0xff == 0);
    if !first.is_some_and(|n| matches!(c.cars[n].laps_left, 1 | 2)) {
        return;
    }
    // 0x7cd04: number of the word in the map file, plus 2, and its new low byte. The high bytes are 0
    // in the file. The surface words follow the picture words of the 80 by 56 tiles.
    const LAYER: u32 = 80 * 56 * 2;
    for (word, tile) in [
        (0xd78, 0xee), (0x1ef8, 0x6a), (0xdb0, 0xc5), (0x1f30, 0x6a), (0xde8, 0xed), (0x1f68, 0x6a),
        (0xd3f, 0xdb), (0xd77, 0xc5), (0x1ef7, 0x6a), (0xdaf, 0xc5), (0x1f2f, 0x6a), (0xde7, 0xe5),
        (0x1f67, 0x6a), (0xd76, 0xe4), (0x1ef6, 0x6a), (0xdae, 0xe5), (0x1f2e, 0x6a),
    ] {
        let offset: u32 = word * 2 - 4;
        c.state.patches.push(match offset.checked_sub(4 + LAYER) {
            Some(offset) => MapPatch::Surface { offset, value: tile },
            None => MapPatch::Picture { offset, tile },
        });
    }
}

// ── Track 42 ───────────────────────────────────────────────────────────────────────────────

/// `track_decorat4_turn_delay` (`0x3a507`): the faster a car is, the slower it steers.
pub fn decorat4_turn_delay(c: &mut Ctx) {
    for car in c.cars.iter_mut() {
        car.turn_delay = match car.speed as u16 {
            0..=0xc7 => 3,
            0xc8..=0x18f => 4,
            _ => 5,
        };
        if car.turn_delay <= car.turn_counter {
            car.turn_counter = 0;
        }
    }
}

// ── Track 25 ───────────────────────────────────────────────────────────────────────────────

/// `0x40583`: eleven flags (`draw_flags`, `0x40605`) and two sand ramps (`0x405b2`).
pub fn beach1_flags(c: &mut Ctx) {
    let shape = (c.race_frame >> 2 & 3) as u16 + 0x70;
    for at in (0..22).step_by(2) {
        if let Some(p) = on_screen(c, c.state.vars[at] as i16, c.state.vars[at + 1] as i16) {
            queue(c, p, shape, 0x10);
        }
    }
    for (x, y) in [(0x387, 0x487), (0x2e7, 0x507)] {
        match on_screen(c, x, y) {
            Some((x, y)) if x < 0x1bf => queue(c, (x + 1, y), 0x74, 0x10),
            _ => {}
        }
    }
}

/// The 20 pieces of the edges start here, five words each: x, y, how far it has slid, a counter
/// (used in the first piece of a group), the furthest it slides.
const EDGES: usize = 22;

/// `track_beach1_crumbling_edges` (`0x3a8ad`).
pub fn beach1_crumbling_edges(c: &mut Ctx) {
    for piece in 0..20 {
        let at = EDGES + piece * 5;
        let [x, y, slid] = [0, 1, 2].map(|i| c.state.vars[at + i] as i16);
        let (x, shape) = if piece > 7 { (x.wrapping_sub(slid), 0x76) } else { (x.wrapping_add(slid), 0x75) };
        if let Some(p) = on_screen(c, x, y.wrapping_sub(1)) {
            queue(c, p, shape, 0x10);
        }
    }
    for car in c.cars.iter() {
        crumble(&mut c.state.vars, car.x, car.y);
    }
    // 0x3a99a: once the third piece of a group has slid six pixels, the ground under it is gone.
    for (piece, offset, tiles) in [
        (2, 0x428, &[0xc3, 0xc3][..]),
        (6, 0x11aa, &[0xc3, 0xc3]),
        (10, 0x506, &[0xc4, 0xd3, 0xd3, 0xc4]),
        (16, 0x1286, &[0xc4, 0xd3, 0xd3, 0xc4]),
    ] {
        if c.state.vars[EDGES + piece * 5 + 2] == 6 {
            let cells = (offset..).step_by(2).zip(tiles);
            c.state.patches.extend(cells.map(|(offset, &value)| MapPatch::Surface { offset, value }));
        }
    }
}

/// `crumble_edge_near_car` (`0x3aa27`): every third tick of a car near a group, its pieces slide on
/// by a pixel.
fn crumble(vars: &mut [u16; 256], x: i16, y: i16) {
    // x and y limits (exclusive), first piece, number of pieces.
    for (x0, x1, y0, y1, first, count) in [
        (0x10e, 0x12e, 0x358, 0x3d8, 0, 4),
        (0x4ee, 0x50e, 0x278, 0x2f8, 4, 4),
        (0x150, 0x172, 0x348, 0x3e8, 8, 6),
        (0x530, 0x552, 0x258, 0x2f8, 14, 6),
    ] {
        if x <= x0 || x >= x1 || y <= y0 || y >= y1 {
            continue;
        }
        let at = EDGES + first * 5;
        vars[at + 3] = vars[at + 3].wrapping_add(1);
        if vars[at + 3] != 3 {
            continue;
        }
        vars[at + 3] = 0;
        for piece in (at..).step_by(5).take(count) {
            if vars[piece + 2] != vars[piece + 4] {
                vars[piece + 2] = vars[piece + 2].wrapping_add(1);
            }
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(vars: &mut [u16; 256], cars: &mut Cars, track: u16) -> Vec<SfxEvent> {
        let mut events = Vec::new();
        car_on_platform(1, vars, cars, 0, track, false, &mut Speech::default(), &mut events);
        events
    }

    #[test]
    fn a_whole_platform_shakes_and_a_missing_one_is_a_hole() {
        let (mut vars, mut cars) = ([0; 256], Cars::default());
        cars[0].on_screen = 1;
        assert_eq!(on(&mut vars, &mut cars, 1), [SfxEvent::PlaySfx(0x53)]);
        assert_eq!(on(&mut vars, &mut cars, 1), []);
        assert_eq!((vars[7], cars[0].state), (2, 0));

        vars[6] = 3; // falling: nothing happens to the car yet
        on(&mut vars, &mut cars, 1);
        assert_eq!((vars[7], cars[0].state), (2, 0));

        vars[6] = GONE;
        assert_eq!(on(&mut vars, &mut cars, 0x12), []);
        assert_eq!(cars[0].state, 0x20);
        assert_eq!(on(&mut vars, &mut cars, 1), [SfxEvent::PlaySpeech(0x105)]);
    }

    #[test]
    fn an_edge_slides_every_third_tick_up_to_its_limit() {
        let mut vars = [0; 256];
        for piece in 0..4 {
            vars[EDGES + piece * 5 + 4] = piece as u16;
        }
        (0..12).for_each(|_| crumble(&mut vars, 0x110, 0x360));
        assert_eq!([0, 1, 2, 3].map(|p| vars[EDGES + p * 5 + 2]), [0, 1, 2, 3]);
    }
}
