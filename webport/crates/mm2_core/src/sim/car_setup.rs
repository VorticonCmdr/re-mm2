//! Deriving a car's handling values from an editor course's parameters.
//!
//! An editor course stores `engine` (a word) and `acceleration`/`grip` sliders (0..9) plus
//! `weather`; the game turns these into the car's actual values. The conversions are the
//! ones documented in `docs/file-formats.md#courses-coursxxxdat` (read from the code):
//!
//! - top speed = `engine * 1.25` (i.e. `engine * 5 / 4`)
//! - speedo reading = `engine / 2 - 56` "MPH"
//! - acceleration = slider `+ 5`
//! - grip = slider `* 2`;  drag = slider `/ 2 + 1`
//! - on ice (weather 1) grip is always 2 and drag 1, whatever the slider
//!
//! Pure integer math (no runtime tables), so this is portable and testable now. The
//! tick-level use of these values lives in `update_car_motion` (`0x16210`), ported later
//! against the CarPhysicsTest / DOSBox oracle.

/// Course weather (`docs/file-formats.md`): 0 normal, 1 icy, 2 windy, 3 stormy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Normal,
    Icy,
    Windy,
    Stormy,
}

impl Weather {
    pub fn from_byte(b: u8) -> Weather {
        match b {
            1 => Weather::Icy,
            2 => Weather::Windy,
            3 => Weather::Stormy,
            _ => Weather::Normal,
        }
    }
    pub fn is_icy(self) -> bool {
        matches!(self, Weather::Icy)
    }
}

/// A car's derived handling values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarSetup {
    pub top_speed: i32,
    /// The speedometer number shown to the player.
    pub speedo_mph: i32,
    pub acceleration: i32,
    pub grip: i32,
    pub drag: i32,
}

/// Derive handling from an editor course's `engine` word, `accel`/`grip` sliders (0..9)
/// and weather. Mirrors the documented formulas, with the ice override.
pub fn car_setup(engine: u16, accel_slider: u8, grip_slider: u8, weather: Weather) -> CarSetup {
    let engine = engine as i32;
    let (grip, drag) = if weather.is_icy() {
        (2, 1)
    } else {
        (grip_slider as i32 * 2, grip_slider as i32 / 2 + 1)
    };
    CarSetup {
        top_speed: engine * 5 / 4,
        speedo_mph: engine / 2 - 56,
        acceleration: accel_slider as i32 + 5,
        grip,
        drag,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_from_byte() {
        assert_eq!(Weather::from_byte(0), Weather::Normal);
        assert_eq!(Weather::from_byte(1), Weather::Icy);
        assert_eq!(Weather::from_byte(2), Weather::Windy);
        assert_eq!(Weather::from_byte(3), Weather::Stormy);
        assert_eq!(Weather::from_byte(7), Weather::Normal); // out of range -> normal
    }

    #[test]
    fn derives_documented_formulas() {
        // engine 600: top = 600*5/4 = 750; speedo = 300-56 = 244.
        let s = car_setup(600, 4, 3, Weather::Normal);
        assert_eq!(s.top_speed, 750);
        assert_eq!(s.speedo_mph, 244);
        assert_eq!(s.acceleration, 9); // 4 + 5
        assert_eq!(s.grip, 6); // 3 * 2
        assert_eq!(s.drag, 2); // 3/2 + 1 = 1 + 1
    }

    #[test]
    fn grip_and_drag_across_slider_range() {
        for g in 0u8..=9 {
            let s = car_setup(400, 0, g, Weather::Normal);
            assert_eq!(s.grip, g as i32 * 2);
            assert_eq!(s.drag, g as i32 / 2 + 1);
        }
    }

    #[test]
    fn ice_overrides_grip_and_drag() {
        // Whatever the slider, ice forces grip 2 / drag 1.
        for g in 0u8..=9 {
            let s = car_setup(400, 3, g, Weather::Icy);
            assert_eq!((s.grip, s.drag), (2, 1));
        }
        // but engine/accel are unaffected by weather
        let s = car_setup(400, 3, 9, Weather::Icy);
        assert_eq!(s.acceleration, 8);
        assert_eq!(s.top_speed, 500);
    }
}
