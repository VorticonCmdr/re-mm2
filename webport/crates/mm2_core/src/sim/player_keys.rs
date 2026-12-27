//! The keys of the players in a race (`read_controls`, `0x151ce`).

use crate::platform::{Controls, InputState};

/// One set of keys as scan codes: accelerate, brake, left, right. 0 = no key.
type Keys = [u8; 4];
const QAOP: Keys = [0x10, 0x1e, 0x18, 0x19];
const LEFT_SHIFT: Keys = [0x2a, 0x1d, 0x2c, 0x2d];
const FC: Keys = [0x21, 0x2e, 0x2c, 0x2d];
const OL: Keys = [0x18, 0x26, 0x1a, 0x1b];
const RIGHT_SHIFT: Keys = [0x36, 0x7d, 0x27, 0x28];
/// `read_keys_p3` (`0x15760`). There is no key to accelerate.
const THIRD: Keys = [0, 0x4b, 0x50, 0x51];

/// What drives a car.
enum Source {
    Keys(Keys),
    /// These players accelerate all the time; their first key brakes.
    Always(Keys),
    /// The joystick with this number.
    Stick(usize),
}

fn keys(input: &InputState, set: Keys) -> u8 {
    let bits = [Controls::ACCEL, Controls::BRAKE, Controls::LEFT, Controls::RIGHT];
    set.into_iter().zip(bits).filter(|&(key, _)| key != 0 && input.key(key)).fold(0, |all, (_, bit)| all | bit)
}

// mm2_fn 0x151ce  read_controls
/// `sets` are the choices for 1, 2, 3 and 4 players (`0x98a10`). `input.controls` are the joysticks;
/// player 1 of a race for one can always use the first.
pub fn read_controls(input: &InputState, players: u16, sets: [u16; 4]) -> InputState {
    use Source::*;
    let cars: Vec<Source> = match (players, sets[(players.clamp(1, 4) - 1) as usize]) {
        (0 | 1, 1) => vec![Stick(0)],
        (0 | 1, _) => vec![Keys(QAOP)],
        (2, 0) => vec![Keys(LEFT_SHIFT), Keys(OL)],
        (2, 1) => vec![Keys(FC), Keys(RIGHT_SHIFT)],
        (2, 2) => vec![Stick(0), Keys(QAOP)],
        (2, _) => vec![Stick(0), Stick(1)],
        (3, 0) => vec![Stick(0), Keys(LEFT_SHIFT), Keys(OL)],
        (3, 1) => vec![Stick(0), Keys(FC), Keys(RIGHT_SHIFT)],
        (3, 2) => vec![Stick(0), Stick(1), Keys(QAOP)],
        (3, _) => vec![Always(LEFT_SHIFT), Always(OL), Always(THIRD)],
        (_, 0) => vec![Stick(0), Stick(1), Keys(LEFT_SHIFT), Keys(OL)],
        (_, 1) => vec![Stick(0), Stick(1), Keys(FC), Keys(RIGHT_SHIFT)],
        (_, _) => vec![Stick(0), Always(LEFT_SHIFT), Always(OL), Always(THIRD)],
    };
    let mut out = *input;
    out.controls = Default::default();
    for (car, source) in cars.into_iter().enumerate() {
        out.controls[car].bits = match source {
            Keys(set) => keys(input, set),
            Always(set) => {
                let bits = keys(input, set);
                let brake = if bits & Controls::ACCEL != 0 { Controls::BRAKE } else { 0 };
                bits | brake | Controls::ACCEL
            }
            Stick(n) => input.controls[n].bits,
        };
    }
    // 0x154dd: in the last set the player with the joystick accelerates all the time too.
    if players > 3 && sets[3] > 1 {
        out.controls[0].bits |= Controls::ACCEL;
    }
    if players <= 1 {
        out.controls[0].bits |= input.controls[0].bits;
    }
    // Button 0x80 ends the pictures after a finish.
    out.controls[0].bits |= input.controls[0].bits & 0x80;
    out
}

/// The same for a time trial: the player whose `turn` it is (from 1) of so many uses the keys that they
/// have in a race of that many, and drives car 1.
pub fn read_trial_controls(input: &InputState, turn: (u16, u16), sets: [u16; 4]) -> InputState {
    let mut out = read_controls(input, turn.1, sets);
    if turn.1 > 1 {
        out.controls[0] = out.controls[turn.0.clamp(1, 4) as usize - 1];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_players_share_the_keyboard() {
        let mut input = InputState::default();
        for key in [0x2a, 0x2c, 0x26, 0x1b] {
            input.set_key(key, true);
        }
        let out = read_controls(&input, 2, [0; 4]);
        assert_eq!(out.controls[0].bits, Controls::ACCEL | Controls::LEFT);
        assert_eq!(out.controls[1].bits, Controls::BRAKE | Controls::RIGHT);
    }

    #[test]
    fn third_of_three_always_accelerates() {
        let mut input = InputState::default();
        input.set_key(0x4b, true);
        input.set_key(0x2a, true);
        let out = read_controls(&input, 3, [0, 0, 3, 0]);
        assert_eq!(out.controls[0].bits, Controls::ACCEL | Controls::BRAKE);
        assert_eq!(out.controls[1].bits, Controls::ACCEL);
        assert_eq!(out.controls[2].bits, Controls::ACCEL | Controls::BRAKE);
    }
}
