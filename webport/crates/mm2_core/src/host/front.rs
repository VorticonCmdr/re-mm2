//! Runs the front end ([`crate::front`]): hands it the input, the files and the saves, shows its
//! pictures and starts what it asks for.

use super::editor::{has_courses, EditorScene};
use super::{Host, HostApp, Stage};
use crate::front::{FrontSound, Options, Request, Runner};
use crate::kit::Start;
use crate::platform::Framebuffer;
use crate::sound::game_sound::GameSound;

/// One frame of the front end. It goes on where it stopped, also after a race or the editor.
pub fn step<H: Host>(app: &mut HostApp, host: &mut H) -> Option<Stage> {
    let sound = app.sound.enabled;
    let clock = app.clock;
    let front = app.front.get_or_insert_with(|| Box::new(Runner::new(Options { sound, clock, skip_videos: false })));
    front.set_input(app.input);
    if let Some(outcome) = app.race_outcome.take() {
        let fb = Framebuffer::new(app.fb.width, app.fb.height);
        front.race_done(outcome, std::mem::replace(&mut app.fb, fb));
    }
    loop {
        let request = front.resume();
        // Before the request: a sound may come in the same breath as the next file.
        play(&mut app.sound, host, &front.take_sounds());
        let next = match request {
            None => Some(Stage::Quit),
            Some(Request::Frame) => {
                if let Some(mut fb) = front.take_frame() {
                    std::mem::swap(&mut app.fb, &mut fb);
                    front.return_frame(fb);
                }
                None
            }
            Some(Request::Read(path)) => {
                front.answer(host.read(&path));
                continue;
            }
            Some(Request::Load(key)) => {
                front.answer(host.load(&key));
                continue;
            }
            Some(Request::Save(key, bytes)) => {
                host.save(&key, &bytes);
                continue;
            }
            Some(Request::Race(setup)) => {
                app.pending_race = Some(setup);
                Some(Stage::InGame)
            }
            Some(Request::Editor(load)) => {
                let start = if load { Start::Edit } else { Start::New };
                app.editor_scene = Some(Box::new(EditorScene::new(host, start)));
                Some(Stage::Editor)
            }
            Some(Request::ChooseCourse(at)) => {
                app.editor_scene = Some(Box::new(EditorScene::new(host, Start::Choose(at))));
                Some(Stage::Editor)
            }
            Some(Request::HasCourses) => {
                front.answer(has_courses(host).then(Vec::new));
                continue;
            }
        };
        return next;
    }
}

/// The sounds of a frame.
fn play<H: Host>(out: &mut GameSound, host: &H, sounds: &[FrontSound]) {
    for &sound in sounds {
        match sound {
            FrontSound::Music(id) => out.play_music(id, host),
            FrontSound::Sfx(id) => out.play_sfx(id),
            FrontSound::Stop => out.stop_sounds(),
            FrontSound::Sample(channel, sample, period) => out.play_sample(channel as i32, sample as i32, period as i32),
            FrontSound::VideoSounds => out.load_video_sounds(host),
            FrontSound::RaceSounds => out.load_race_sounds(host),
            FrontSound::FadeSong => out.fade_song_out(),
            FrontSound::LogoStart => out.start_logo(),
            FrontSound::Logo(id) => out.play_logo_sound(id),
            FrontSound::Pitch(channel, period) => out.set_effect_pitch(channel as i32, period as i32),
            FrontSound::Switches { cd_level, speech } => {
                out.set_cd_level(cd_level);
                out.speech_on = speech;
            }
        }
    }
}
