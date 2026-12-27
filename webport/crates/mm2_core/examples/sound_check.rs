//! The port's half of `tools/parity/sound/emu.py`. Reads one random state per line with a few
//! requests and what the original asked its mixer for; prints the port's state after each request,
//! and its voices next to those that the original's requests give on the same mixer.
//! Usage: sound_check GAME_DIR < cases

use mm2_core::platform::Assets;
use mm2_core::sim::race::{Driver, Race, SfxEvent};
use mm2_core::sound::{game_sound::GameSound, mixer::MixSample};
use std::io::BufRead;

struct Dir(String);
impl Assets for Dir {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("{}/{path}", self.0)).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}

fn new_sound(dir: &Dir) -> GameSound {
    let mut sound = GameSound::default();
    sound.init(true, dir);
    for n in 1..=300 {
        sound.mixer.set_sample(n, MixSample::build(&[1; 8], 8, 8));
    }
    sound
}

fn computer() -> Driver {
    Driver::Cpu { driver: Default::default(), params: mm2_core::sim::cpu::CpuParams::from_words([0; 9]) }
}

fn main() {
    let dir = Dir(std::env::args().nth(1).expect("game directory"));
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut words = line.split_whitespace().map(|w| w.parse::<i64>().unwrap());
        let mut next = || words.next().unwrap();
        let (mut sound, mut original) = (new_sound(&dir), new_sound(&dir));
        sound.enabled = next() != 0;
        sound.demo_mode = next() != 0;
        sound.active = next() != 0;
        sound.large_set = next() != 0;
        sound.current_set = Some(next() as u8);
        sound.speech_on = next() != 0;
        sound.effect_channel = next() as u8;
        sound.engine_on = std::array::from_fn(|_| next() != 0);
        sound.engine_ids = std::array::from_fn(|_| next() as u8);
        sound.skid_channel = next() as u8;
        let mut race = Race { drivers: std::array::from_fn(|_| computer()), track: next() as u16, car_count: next() as u16, skid_car: next() as usize, ..Race::default() };
        sound.skid_on = race.skid_car != 0;
        race.active = [true; 4];
        for c in 0..4 {
            if c < race.car_count as usize {
                race.drivers[c] = Driver::Human { input_slot: c };
            }
        }
        race.round.round_over = next() as _;
        race.finish.early_win = next() as u16;
        race.speech.delay = next() as u16;
        race.speech.off = !sound.can_speak();
        race.rng = mm2_core::Rng::from_state(next() as u8, next() as u8, next() as u8);
        let mut out = vec![];
        for _ in 0..next() {
            for car in race.cars.iter_mut() {
                car.state = next() as _;
                car.height = next() as _;
                car.speed = next() as _;
                car.on_screen = next() as _;
                car.slide_angle = next() as _;
                car.travel_angle = next() as _;
            }
            let (op, arg) = (next(), next());
            race.sfx_events.clear();
            match op {
                0 => sound.play_sfx(arg as u8),
                1 => race.speech.say(arg as u16, &mut race.sfx_events),
                2 => race.sfx_events.push(SfxEvent::StopSounds),
                3 => sound.stop_effect_channel(arg as i32),
                4 => race.engine_sounds([0, 1, 2, 3].map(|c: usize| race.cars[c].speed)),
                _ => race.skid_sound(),
            }
            sound.race_events(&race.sfx_events, &dir);
            // The original's calls: 1 channel sample volume period, or 2 channel period.
            for _ in 0..next() {
                if next() == 1 {
                    let [channel, sample, volume, period] = [0; 4].map(|_| next() as i32);
                    original.mixer.play_sample(channel + 4, sample, 0, volume, period);
                } else {
                    let [channel, period] = [0; 2].map(|_| next() as i32);
                    original.mixer.set_period(channel + 4, period);
                }
            }
            let rng = race.rng.state();
            out.extend([sound.effect_channel as i64, sound.skid_on as i64, race.speech.delay as i64]);
            out.extend(sound.engine_on.map(|on| on as i64));
            out.extend([rng.0 as i64, rng.1 as i64, rng.2 as i64]);
            out.extend([sound.request.channel as i64, sound.request.sample as i64, sound.request.period as i64]);
            let voices = |s: &GameSound| (4..10).map(|c| (s.mixer.voice_sample(c), s.mixer.voice_vol(c), s.mixer.voice_step(c))).collect::<Vec<_>>();
            out.push((voices(&sound) == voices(&original)) as i64);
        }
        println!("{}", out.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "));
    }
}
