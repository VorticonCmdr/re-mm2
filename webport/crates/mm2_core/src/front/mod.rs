//! The complete front end of the original: videos, logo, all menus, the modes with their rules and
//! the screens after a race (`game_main` `0x1033f` to `0x2713f`).
//!
//! The original waits inside its screens for the next frame. Here each screen is an `async`
//! function that does the same: [`Runner::step`] continues it up to the next wait, so the code
//! keeps the order of the original and nothing blocks. Files, saves and races are requests to the
//! host, sent through [`Link`].

mod drivers;
mod intro;
mod league;
mod menus;
mod modes;
mod records;
mod results;
pub mod screen;
mod setup_menus;
mod trial;

pub use screen::{Exe, Screen};

use crate::platform::{Framebuffer, InputState, KeyPress};
use crate::rng::Rng;
use screen::kind;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// What the menus fix for the next race; the race host reads it when it builds the scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaceSetup {
    /// `track_number` (`0x8162f`).
    pub track: u16,
    /// A bonus track (55 to 59) with its own rules (`run_bonus_race`, `0x149d0`).
    pub bonus: bool,
    /// `num_players` (`0x8166b`): cars driven by players, or 2 against the computer.
    pub num_players: u16,
    /// The driver in each car (`0x82737`), 0 to 15; 0xff for an empty car.
    pub drivers: [u16; 4],
    /// Their names (`0x986da`), blank for an empty car.
    pub names: [[u8; 6]; 4],
    /// The values of the computer drivers in cars 2 to 4 (`cpu_params`, `0x816cf`).
    pub cpu_values: [[i16; 9]; 3],
    /// `time_trial_mode` (`0x81711`) and `time_trial_laps` (`0x82b03`).
    pub time_trial: bool,
    pub laps: u16,
    /// `head_to_head_vs_cpu` (`0x81715`): two cars with the rules of two players, the second one
    /// driven by the computer.
    pub against_cpu: bool,
    /// Time trial: the player at the wheel (`0x82aff`, from 1) of so many (`0x82783`). It selects
    /// the keys.
    pub turn: (u16, u16),
    /// `team_mode` (`0x8164b`).
    pub team_mode: bool,
    /// The super league, `0x82c71`: the race also waits for the third car.
    pub wait_for_third: bool,
    /// `challenge_level` (`0x816d9`).
    pub level: u16,
    /// `early_win_allowed` (`0x82c65`).
    pub early_win_allowed: bool,
    /// The demo: the race ends after this many frames (`0x82bf7`) or at any key.
    pub demo_frames: Option<u16>,
    /// A course of the construction kit in place of `track`.
    pub course: Option<u16>,
    /// The recorded run to drive against (`ghost_playback`, `0x81737`).
    pub ghost: Option<Vec<u8>>,
    /// `0x81f39`: the last pair of the recording, which no race clears.
    pub last_pair: [u8; 2],
    /// The records of a time trial as digits: race time and lap time (`0x815fd`, `0x81603`).
    pub records: Option<[[u8; 6]; 2]>,
    /// `0x98a18`, `0x98a1a`: the size of the race picture.
    pub view: (u16, u16),
    /// The chosen keys for 1 to 4 players (`0x98a10`-`0x98a16`).
    pub control_sets: [u16; 4],
    /// The memory from `0xa6b4c` to `0xb33a0`, see [`crate::sim::builtin_track::BuiltinTrack::memory`].
    pub memory: Vec<u8>,
}

impl Default for RaceSetup {
    /// One player on track 0 with full size of the picture.
    fn default() -> Self {
        RaceSetup {
            track: 0,
            bonus: false,
            num_players: 1,
            drivers: [0, 1, 2, 3],
            names: [*b"      "; 4],
            cpu_values: [[0; 9]; 3],
            time_trial: false,
            laps: 3,
            against_cpu: false,
            turn: (1, 1),
            team_mode: false,
            wait_for_third: false,
            level: 0,
            early_win_allowed: false,
            demo_frames: None,
            course: None,
            ghost: None,
            last_pair: [0; 2],
            records: None,
            view: (320, 224),
            control_sets: [0; 4],
            memory: Vec::new(),
        }
    }
}

/// What a race leaves behind; the menus read it when the race ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaceOutcome {
    /// Esc in the pause (`0x82cf7`): back to the main menu.
    pub escaped: bool,
    /// `finish_first`-`finish_fourth` (`0x8106d`): car numbers from 1, 0 = not home.
    pub order: [u16; 4],
    /// The place of each car on the road, times 2 (`0x80fe3`).
    pub places: [u16; 4],
    /// `race_result` (`0x8162d`): 1 when player 1 won, otherwise the winning car or team.
    pub result: u16,
    /// `player_scores` (`0x80d0b`) and `team_score` (`0x80d09`) after the last round.
    pub scores: [u16; 4],
    pub team_score: u16,
    /// `early_win` (`0x816f5`) was reached.
    pub early_win: bool,
    /// Every target of the bonus level was hit.
    pub bonus_won: bool,
    /// The race time and the best lap (`0x815f1`, `0x81609`): minutes, tens of seconds, seconds,
    /// tenths, hundredths.
    pub race_time: [u8; 6],
    pub best_lap: [u8; 6],
    /// The recorded keys of a time trial (`ghost_recording`, `0x81b3b`).
    pub recording: Option<Vec<u8>>,
    /// `random_state` after the race: the menus go on from there.
    pub random: (u8, u8, u8),
    /// [`RaceSetup::memory`] after the race.
    pub memory: Vec<u8>,
}

impl Default for RaceOutcome {
    fn default() -> Self {
        RaceOutcome {
            escaped: false,
            order: [0; 4],
            places: [0, 2, 4, 6],
            result: 0,
            scores: [0; 4],
            team_score: 4,
            early_win: false,
            bonus_won: false,
            race_time: [0; 6],
            best_lap: [9, 5, 9, 9, 9, 0],
            recording: None,
            random: Rng::new_race().state(),
            memory: Vec::new(),
        }
    }
}

/// Sounds the front end asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontSound {
    /// `play_music` (`0x19a43`).
    Music(u8),
    /// `play_sfx` (`0x19954`).
    Sfx(u8),
    /// `stop_sounds` (`0x19ab7`).
    Stop,
    /// `play_sample_if_sound_on` (`0x2ff2c`): channel, sample, period.
    Sample(u16, u16, u16),
    /// `load_video_sounds` (`0x2fd54`).
    VideoSounds,
    /// `load_race_sounds`, before the logo.
    RaceSounds,
    /// `fade_song_out` (`0x30874`).
    FadeSong,
    /// The start of the logo with its first sound (`0x3623e`).
    LogoStart,
    /// `play_logo_sound` (`0x3649a`).
    Logo(u8),
    /// `set_effect_pitch` (`0x2fd54`): channel, period.
    Pitch(u16, u16),
    /// CD MUSIC and SPEECH of the options, as loaded or changed.
    Switches { cd_level: i32, speech: bool },
}

/// Why the front end stopped and what it wants from the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The frame is complete.
    Frame,
    Read(String),
    Load(String),
    Save(String, Vec<u8>),
    Race(Box<RaceSetup>),
    /// The construction kit's editor: a new course, or `true` to change a saved one.
    Editor(bool),
    /// The kit's course menu (`choose_course_loop`, `0x2a032`).
    /// It starts at this place of the list (`0x82b05`).
    ChooseCourse(u16),
    /// Whether there are courses; bytes mean yes.
    HasCourses,
}

/// Parts of the front end without the usual keys, for the shells to help with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moment {
    #[default]
    Menus,
    /// The videos and the logo after the start, which no key ends.
    Intro,
    /// The picture test of the first start, which wants P or Q.
    PageTest,
}

/// The connection between the front end and the host.
#[derive(Default)]
pub struct Link {
    request: Option<Request>,
    bytes: Option<Vec<u8>>,
    outcome: RaceOutcome,
    course: Option<(u16, u16, Vec<u8>)>,
    input: InputState,
    /// A menu that the mouse can move in is open.
    mouse_menu: bool,
    moment: Moment,
    pub sounds: Vec<FrontSound>,
    pub fb: Option<Framebuffer>,
}

type Shared = Arc<Mutex<Link>>;

/// The front end was idle for too long: the original starts again from the first video
/// (`0x21413`).
pub(crate) struct Restart;
type Flow<T = ()> = Result<T, Restart>;

/// Runs the front end frame by frame.
pub struct Runner {
    program: Pin<Box<dyn Future<Output = ()> + Send>>,
    link: Shared,
}

/// How the front end is started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// `sound_enabled` (`0x65d30`), from `control.bin`.
    pub sound: bool,
    /// The clock bytes for the first random numbers (`INT 1Ah`, `0x103b0`).
    pub clock: [u8; 3],
    /// Only for the comparison with the original: leave out the videos and the logo.
    pub skip_videos: bool,
}

impl Runner {
    pub fn new(options: Options) -> Self {
        let link = Shared::default();
        Runner { program: Box::pin(run(link.clone(), options)), link }
    }

    /// Goes on until the front end needs something; `None` when the game is over.
    pub fn resume(&mut self) -> Option<Request> {
        match self.program.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(()) => None,
            Poll::Pending => self.with(|l| l.request.take()).or(Some(Request::Frame)),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Link) -> T) -> T {
        f(&mut self.link.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_input(&self, input: InputState) {
        self.with(|l| l.input = input);
    }
    pub fn answer(&self, bytes: Option<Vec<u8>>) {
        self.with(|l| l.bytes = bytes);
    }
    /// The race is over; `fb` holds its last picture.
    pub fn race_done(&self, outcome: RaceOutcome, fb: Framebuffer) {
        self.with(|l| {
            l.outcome = outcome;
            l.fb = Some(fb);
        });
    }
    /// The kit is closed; `fb` holds its last picture. The chosen course: its place in the list, its
    /// number (from 1) and the 16 letters of its name.
    pub fn kit_done(&self, course: Option<(u16, u16, Vec<u8>)>, fb: Framebuffer) {
        self.with(|l| {
            l.course = course;
            l.fb = Some(fb);
        });
    }
    /// Whether the front end is somewhere that the menu keys do not work.
    pub fn moment(&self) -> Moment {
        self.link.lock().unwrap().moment
    }

    /// The menu on the screen can be used with the mouse.
    pub fn wants_mouse(&self) -> bool {
        self.link.lock().unwrap().mouse_menu
    }
    pub fn take_sounds(&self) -> Vec<FrontSound> {
        self.with(|l| std::mem::take(&mut l.sounds))
    }
    /// The finished picture of this frame.
    pub fn take_frame(&self) -> Option<Framebuffer> {
        self.with(|l| l.fb.take())
    }
    /// Gives a taken picture back, so that its memory is used again.
    pub fn return_frame(&self, fb: Framebuffer) {
        self.with(|l| l.fb = Some(fb));
    }
}

/// Gives control back to the host once.
struct Pause(bool);
impl Future for Pause {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

async fn run(link: Shared, options: Options) {
    let mut f = Front::new(link, options);
    f.exe = Exe(Arc::new(f.read("_MM2_.EXE").await.unwrap_or_default()));
    let [dh, cl, ch] = options.clock;
    f.rng = Rng::from_state(dh, cl, ch);
    while f.game_main().await.is_err() {
        // `clear_all_variables`: only the saved data and the sound settings stay.
        let mut next = Front::new(f.link.clone(), options);
        next.exe = f.exe;
        next.saved = f.saved;
        next.party_names = f.party_names;
        next.cd_volume = f.cd_volume;
        next.speech = f.speech;
        next.rng = Rng::from_state(dh, cl, ch);
        f = next;
    }
}

/// The address the saved data (`present\nvrfile.dat`) is loaded to, and its length.
const SAVED: usize = 0x98610;
const SAVED_LEN: usize = 0x410;
const NAMES: usize = 0x986da;
/// No driver.
const NONE: i32 = 0xff;

/// `player_driver` (`0x82757`): the driver of a player and the races won so far.
#[derive(Clone, Copy)]
struct Player {
    driver: i32,
    wins: i32,
}

pub(crate) struct Front {
    link: Shared,
    options: Options,
    exe: Exe,
    s: Screen,
    rng: Rng,
    saved: Vec<u8>,
    /// `0x98546`: the names of the last party.
    party_names: Vec<u8>,
    /// `tick_count` (`0x162a44`).
    ticks: u32,
    typed: Vec<KeyPress>,
    /// `controls_p1` (`0x806b6`) and `old_menu_keys` (`0x826ad`).
    keys: u8,
    old: u8,
    /// How far the mouse moved since the last key it made (`0x82ce7`, `0x82ce9`), left and up.
    way: (i32, i32),
    esc_held: bool,
    /// `0x82cf5`.
    esc_before: bool,
    /// `escape_pressed` (`0x82cf7`), `quit_game` (`0x82d23`).
    escape: bool,
    quit: bool,
    /// `menu_selection`, `menu_last_item`, `menu_item_count`, `menu_selected`.
    sel: i32,
    last: i32,
    count: i32,
    selected: bool,
    cursor: (i32, i32),
    /// `menu_animation` (`0x82abb`).
    anim: [i32; 32],
    /// `menu_idle_count` (`0x82bd1`); `0x82cbf`: a demo ran and no key was pressed since.
    idle: i32,
    demo_ran: bool,
    demo_mode: bool,
    /// `0x82bf9`.
    demo_number: i32,
    /// `0x82bf7`.
    demo_frames: i32,
    /// `late_panning` (`0x65d23`).
    late_panning: u8,
    /// `editor_mode` (`0x984be`): 0 game, 1 kit menu, 2 kit race, 3 kit time trial.
    kit: i32,
    /// The course of the construction kit: number and name (`0xb0354`).
    course: Option<(u16, Vec<u8>)>,
    /// `0x82bd5`, `0x82bd7`: item and players to return to after a demo.
    back: (i32, i32),
    /// `0x9704a`: a text is on both pages when this reaches 2.
    drawn: i32,
    /// `0x82ab7`.
    waited: i32,
    /// `0x82c6d`, `0x82c6f`.
    choosing_tournament: bool,
    tournament: i32,
    /// `falling_sprites` (`0x82a3b`): sprite, x, y.
    falling: [[i32; 3]; 16],
    /// `0x82783` (players of the mode) and `num_players` (`0x8166b`).
    players: i32,
    humans: i32,
    team: bool,
    sound: bool,
    /// `0x82c1d`: effects are allowed.
    effects: bool,
    cd_volume: i32,
    speech: bool,
    /// `0x82cf1`: when the short "get ready" song began.
    ready_song: u32,
    /// `player_driver`.
    player: [Player; 4],
    /// `0x82737` and `0x82731`.
    grid: [i32; 16],
    opponents: i32,
    podium: [i32; 4],
    outcome: RaceOutcome,
    /// `track_number`, `cpu_params`, `challenge_level`, `lives`, `bonus_level`, `wins_in_a_row`.
    track: i32,
    cpu_params: usize,
    level: i32,
    lives: i32,
    bonus_level: i32,
    wins_in_a_row: i32,
    early_win_allowed: bool,
    wait_for_third: bool,
    against_cpu: bool,
    time_trial: bool,
    laps: i32,
    /// `0x8280b`: the track in the title.
    title_track: i32,
    /// `0x82bc3`: the kind of race for the title of the track screen.
    race_kind: i32,
    /// `track_list_index`, `0x82b13` (open the screen briefly), `0x82b1f`, `0x82b21`.
    list_index: i32,
    intro_open: bool,
    choosing_track: bool,
    list_step: i32,
    /// `0x82bb7`: the drivers go to `grid` in place of `player`.
    to_grid: bool,
    /// `0x82b2b`: what the driver selection shows: challenge, head-to-head, league, time trial.
    one_player_mode: i32,
    /// `0x8281d`: the kind of podium.
    podium_kind: i32,
    /// `0x82c1f`: a tournament has been won.
    tournament_end: bool,
    /// `0x82b33` and `0x8282f`: within a tournament, and its race number.
    in_tournament: bool,
    race_number: i32,
    /// `0x82837`, `0x82839`: the winner and what was won.
    winner: i32,
    won: i32,
    /// `0x82cbb`.
    party: bool,
    knockout: modes::Knockout,
    league: league::League,
    trial: trial::Trial,
    pick: drivers::Pick,
    /// `0x826fd`, a counter of several screens.
    stage: i32,
    /// `0x826ff`, scratch places of several screens.
    places: [i32; 32],
}

impl Front {
    fn new(link: Shared, options: Options) -> Self {
        Front {
            link,
            options,
            exe: Exe::default(),
            s: Screen::new(),
            rng: Rng::new_race(),
            saved: vec![0; SAVED_LEN],
            party_names: vec![0; 0x60],
            ticks: 0,
            typed: Vec::new(),
            keys: 0,
            old: 0,
            way: (0, 0),
            esc_held: false,
            esc_before: false,
            escape: false,
            quit: false,
            sel: 0,
            last: 0,
            count: 0,
            selected: false,
            cursor: (0, 0),
            anim: [0; 32],
            idle: 0,
            demo_ran: false,
            demo_mode: false,
            demo_number: 0,
            demo_frames: 0,
            late_panning: 0,
            kit: 0,
            course: None,
            back: (0, 0),
            drawn: 0,
            waited: 0,
            choosing_tournament: false,
            tournament: 0,
            falling: [[0; 3]; 16],
            players: 0,
            humans: 0,
            team: false,
            sound: options.sound,
            effects: false,
            cd_volume: 0,
            speech: true,
            ready_song: 0,
            player: [Player { driver: 0, wins: 0 }; 4],
            grid: [0; 16],
            opponents: 0,
            podium: [0; 4],
            outcome: RaceOutcome::default(),
            track: 0,
            cpu_params: 0,
            level: 0,
            lives: 0,
            bonus_level: 0,
            wins_in_a_row: 0,
            early_win_allowed: false,
            wait_for_third: false,
            against_cpu: false,
            time_trial: false,
            laps: 0,
            title_track: 0,
            race_kind: 0,
            list_index: 0,
            intro_open: false,
            choosing_track: false,
            list_step: 0,
            to_grid: false,
            one_player_mode: 0,
            podium_kind: 0,
            tournament_end: false,
            in_tournament: false,
            race_number: 0,
            winner: 0,
            won: 0,
            party: false,
            knockout: Default::default(),
            league: Default::default(),
            trial: Default::default(),
            pick: Default::default(),
            stage: 0,
            places: [0; 32],
        }
    }

    // ---- the host

    fn host<T>(&self, f: impl FnOnce(&mut Link) -> T) -> T {
        f(&mut self.link.lock().unwrap_or_else(|e| e.into_inner()))
    }

    async fn ask(&self, request: Request) {
        self.host(|l| l.request = Some(request));
        Pause(false).await;
    }

    /// A game file, by its original name.
    async fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.ask(Request::Read(path.to_uppercase().replace('\\', "/"))).await;
        self.host(|l| l.bytes.take())
    }

    /// A saved file: from the storage, otherwise as it came with the game.
    async fn load(&self, key: &str, path: &str) -> Option<Vec<u8>> {
        self.ask(Request::Load(key.into())).await;
        match self.host(|l| l.bytes.take()) {
            Some(b) => Some(b),
            None => self.read(path).await,
        }
    }

    async fn save(&self, key: &str, bytes: Vec<u8>) {
        self.ask(Request::Save(key.into(), bytes)).await;
    }

    fn emit(&self, sound: FrontSound) {
        if self.sound {
            self.host(|l| l.sounds.push(sound));
        }
    }

    // mm2_fn 0x19a43
    fn music(&mut self, id: u8) {
        if self.sound && id == 0x82 {
            self.ready_song = self.ticks;
        }
        self.emit(FrontSound::Music(id));
    }

    // mm2_fn 0x19954
    fn sfx(&mut self, id: u8) {
        if self.effects && !self.demo_mode {
            self.emit(FrontSound::Sfx(id));
        }
    }

    fn sound_switches(&mut self) {
        self.emit(FrontSound::Switches { cd_level: self.cd_volume, speech: self.speech });
    }

    fn stop_sounds(&mut self) {
        self.emit(FrontSound::Stop);
    }

    fn random(&mut self) -> i32 {
        self.rng.next_u8() as i32
    }

    // ---- frames

    /// `wait_next_tick` (`0x1056f`): shows the frame.
    // mm2_fn 0x1056f
    async fn wait(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        self.s.frame();
        let mut fb = self.host(|l| l.fb.take()).unwrap_or_else(|| Framebuffer::new(320, 224));
        self.s.show(&mut fb);
        self.host(|l| l.fb = Some(fb));
        let mouse = self.kit != 0;
        self.host(|l| l.mouse_menu = mouse);
        self.ask(Request::Frame).await;
        let input = self.host(|l| l.input);
        self.way = if mouse {
            (self.way.0 - input.mouse.dx as i32, self.way.1 - input.mouse.dy as i32)
        } else {
            (0, 0)
        };
        self.typed.extend_from_slice(input.typed());
        self.esc_held = input.key(1);
    }

    /// `read_menu_keys` (`0x262d2`).
    // mm2_fn 0x262d2
    fn read_keys(&mut self) {
        let input = self.host(|l| l.input);
        // Without a keyboard (tests, touch) the first control set stands for the keys.
        self.keys = input.controls[0].bits;
        if input.has_keyboard {
            const MENU_KEYS: [(u8, u8); 9] = [
                (0x10, 0x40), (0x18, 0x20), (0x1c, 0x80), (0x7c, 0x80), (0x1e, 0x10),
                (0xa8, 1), (0xb0, 2), (0xad, 8), (0xab, 4),
            ];
            self.keys = MENU_KEYS.iter().filter(|k| input.key(k.0)).fold(0, |bits, k| bits | k.1);
        }
    }

    /// `menu_mouse_input` (`0x2f3fb`), after `menu_frame` in the menus of the construction kit: the
    /// mouse makes an arrow key every 48 pixels, but none beyond the ends of the menu.
    fn mouse_keys(&mut self) {
        const STEP: i32 = 0x30;
        let mut new = 0;
        if self.way.1.abs() >= STEP {
            let (key, end) = if self.way.1 > 0 { (1, 0) } else { (2, self.last) };
            if self.sel != end {
                new |= key;
            }
            self.way.1 = 0;
        }
        if self.way.0.abs() >= STEP {
            new |= if self.way.0 > 0 { 4 } else { 8 };
            self.way.0 = 0;
        }
        self.keys |= new;
        self.old &= !new;
        if self.host(|l| l.input.mouse.left) {
            self.keys |= 0x80;
        }
    }

    /// `menu_frame` (`0x1d42c`): draws the queued sprites, shows the page, waits and reads the keys.
    // mm2_fn 0x1d42c
    async fn menu_frame(&mut self) {
        self.s.draw_queue();
        self.s.mask();
        self.s.tick = (self.s.tick + 1) & 0xffff;
        let (page, start) = match (self.late_panning, self.s.page) {
            (0, 0) => (0x4800, 0x4800),
            (0, _) => (0, 0),
            (_, 0) => (0x4800, 0),
            _ => (0, 0x4800),
        };
        self.s.page = page;
        self.s.start = start;
        self.wait().await;
        self.s.restore((self.s.page == 0) as usize);
        self.read_keys();
    }

    /// `fade_out` (`0x1d270`).
    // mm2_fn 0x1d270
    async fn fade_out(&mut self) {
        self.s.draw_queue();
        self.fade_out_palette().await;
    }

    // mm2_fn 0x1d275
    async fn fade_out_palette(&mut self) {
        for _ in 0..16 {
            self.wait().await;
            self.s.darken();
        }
    }

    /// `open_menu_screen` (`0x1cf5f`).
    // mm2_fn 0x1cf5f
    async fn open_screen(&mut self) {
        self.fade_out().await;
        self.s.clear();
    }

    /// Key `bit` went down in this frame.
    fn pressed(&self, bit: u8) -> bool {
        self.keys & bit != 0 && self.old & bit == 0
    }

    /// `begin_escape_check` (`0x1be74`).
    fn watch_escape(&mut self) {
        self.escape = false;
        self.esc_before = self.esc_held;
    }

    /// `check_escape` (`0x1be8a`).
    // mm2_fn 0x1be8a
    fn check_escape(&mut self) -> bool {
        if self.esc_held && !self.esc_before {
            self.escape = true;
            return true;
        }
        self.esc_before = self.esc_held;
        false
    }

    // ---- pictures, sheets, texts

    /// `load_menu_pcx` (`0x1d637`) with the name at `name` in the program.
    async fn load_pcx(&mut self, name: usize) {
        let path = self.exe.name(name);
        if let Some(p) = self.read(&path).await.and_then(|b| screen::unpack_pcx(&b)) {
            self.s.set_picture(p);
        }
    }

    /// `load_menu_picture` (`0x1d5e5`) to all three pages.
    // mm2_fn 0x1d5e5
    async fn picture(&mut self, name: usize) {
        self.load_pcx(name).await;
        self.s.use_colours(0, 0xa0);
        self.s.picture_to_pages(false);
    }

    /// `load_menu_background_named` (`0x25c3b`).
    // mm2_fn 0x1d59b
    // mm2_fn 0x25c3b
    async fn background(&mut self, name: usize) {
        self.load_pcx(name).await;
        self.s.use_colours(0xa0, 0x60);
        self.s.picture_to_pages(true);
    }

    /// `load_menu_background` (`0x25c36`).
    async fn menu_background(&mut self) {
        self.background(0x60c47).await;
    }

    /// `set_menu_colours_from` (`0x25c05`).
    async fn colours(&mut self, name: usize) {
        self.load_pcx(name).await;
        self.s.use_colours(0, 0xa0);
    }

    /// `set_background_colours_from` (`0x25c20`).
    async fn background_colours(&mut self, name: usize) {
        self.load_pcx(name).await;
        self.s.use_colours(0xa0, 0x60);
    }

    /// `load_sprite_sheet` (`0x1ddc8`): `def` holds the name and the list of sprites.
    // mm2_fn 0x1ddc8
    async fn sheet(&mut self, def: usize) {
        self.load_pcx(self.exe.ptr(def)).await;
        self.cut(def);
    }

    /// `cut_sprite_sheet` (`0x1ddd5`): more sprites from the same picture.
    fn cut(&mut self, def: usize) {
        self.s.sheet.cut(&self.s.picture, &self.exe, self.exe.ptr(def + 4));
    }

    async fn sheets(&mut self, defs: &[usize]) {
        self.s.sheet.restart();
        for &def in defs {
            self.sheet(def).await;
        }
    }

    async fn font_sheet(&mut self, def: usize) {
        self.load_pcx(self.exe.ptr(def)).await;
        self.s.font.restart();
        self.s.font.cut(&self.s.picture, &self.exe, self.exe.ptr(def + 4));
    }

    /// `load_menu_font` (`0x1e41e`).
    // mm2_fn 0x1e41e
    async fn menu_font(&mut self) {
        self.font_sheet(0x61330).await;
    }

    /// `load_name_letters` (`0x2576a`).
    async fn name_letters(&mut self) {
        self.load_pcx(0x60cf9).await;
        self.s.cut_letters();
    }

    /// `load_name_tags` (`0x1ddb8`).
    async fn name_tags(&mut self) {
        self.s.tags = self.s.sheet.end;
        self.sheet(0x61958).await;
    }

    /// `load_driver_picture` (`0x1dd6f`): the driver's figure; `load` when the picture is not
    /// there yet.
    // mm2_fn 0x1dd6f
    async fn driver_picture(&mut self, driver: i32, load: bool) {
        if load {
            self.load_pcx(0x60d23).await;
        }
        let list = 0x62114 + driver as usize * 10;
        self.s.sheet.cut(&self.s.picture, &self.exe, list);
    }

    /// `load_driver_faces` (`0x256e8`): two 48 x 48 faces of each driver; `second` takes the other
    /// two of the picture.
    // mm2_fn 0x256e8
    async fn driver_faces(&mut self, drivers: &[i32], second: bool) {
        for &driver in drivers {
            self.load_pcx(self.exe.ptr(0x631c0 + driver as usize * 4)).await;
            let from = if second { 0x60 } else { 0 };
            for tile in 0..2 {
                self.s.tile_to_sheet(from + tile * 48, self.s.faces + tile * 0x900);
            }
            self.s.faces += 0x1200;
        }
    }

    fn driver_name(&self, driver: i32) -> &[u8] {
        let at = NAMES - SAVED + (driver as usize & 15) * 6;
        &self.saved[at..at + 6]
    }

    /// `draw_name_tag` (`0x257d7`).
    // mm2_fn 0x257d7
    fn draw_tag(&mut self, driver: i32, tag: i32) {
        let name = self.driver_name(driver).to_vec();
        self.s.write_tag(self.s.tags + tag as usize * 0x180, &name);
    }

    fn draw_all_tags(&mut self) {
        for driver in 0..16 {
            self.draw_tag(driver, driver);
        }
    }

    /// `centre_name_tag` (`0x258c1`): how far a name moves to stand in the middle. Every blank
    /// counts, also one inside a name.
    // mm2_fn 0x258c1
    fn tag_shift(&self, driver: i32) -> i32 {
        self.driver_name(driver).iter().filter(|&&c| c == b' ').count() as i32 * 4
    }

    fn text(&mut self, addr: usize) {
        self.s.text(&self.exe.text(addr));
    }
    fn texts(&mut self, addrs: &[usize]) {
        for &a in addrs {
            self.text(a);
        }
    }
    fn highlighted(&mut self, addr: usize) {
        self.s.text_highlighted(&self.exe.text(addr));
    }
    /// `draw_text_at` (`0x1e442`).
    fn blinking(&mut self, addr: usize, at: u16) {
        self.s.blinking_text(&self.exe.text(addr), at);
    }

    // ---- the cursor

    /// `check_menu_select` (`0x1ccd7`): the step of the cursor.
    // mm2_fn 0x1ccd7
    fn check_select(&mut self) -> i32 {
        if self.pressed(0x80) {
            self.sfx(0x88);
            self.selected = true;
            return 0;
        }
        let mut step = 0;
        if self.pressed(1) {
            self.sfx(0x87);
            step = -1;
        }
        if self.pressed(2) {
            self.sfx(0x87);
            step = 1;
        }
        step
    }

    /// The rows of a menu; the cursor starts again at the other end.
    fn step_selection(&mut self, step: i32) {
        self.sel += step;
        if self.sel < 0 {
            self.sel = self.last;
        } else if self.sel == self.count {
            self.sel = 0;
        }
    }

    /// `draw_menu_cursor` (`0x1cd5e`): the left arrow, with `row` pixels for each item. Returns
    /// its x, moved by the blinking, its y and whether it is moved.
    // mm2_fn 0x1cd5e
    fn draw_cursor_rows(&mut self, sprite: i32, row: i32) -> (i32, i32, bool) {
        let moved = self.s.tick & 7 >= 4;
        let x = self.cursor.0 - moved as i32;
        let y = self.cursor.1 + self.sel * row;
        self.s.queue(x, y, sprite, kind::NORMAL);
        (x, y, moved)
    }

    /// `check_menu_select` and `move_menu_cursor` (`0x1cd44`) for a menu of `items`, with the
    /// right arrow `width` pixels further.
    // mm2_fn 0x1cd44
    fn cursor(&mut self, items: i32, sprite: i32, width: impl FnOnce(&Self) -> i32) {
        let step = self.check_select();
        self.count = items;
        self.last = items - 1;
        if step != 0 {
            self.anim = [0; 32];
        }
        self.step_selection(step);
        let (x, y, moved) = self.draw_cursor_rows(sprite, 16);
        let w = width(self);
        self.s.queue(x + w + if moved { 2 } else { 0 }, y, sprite, kind::MIRRORED);
    }

    fn end_frame(&mut self) {
        self.old = self.keys;
    }

    // ---- saved data

    fn saved_w(&self, addr: usize) -> i32 {
        i16::from_le_bytes([self.saved[addr - SAVED], self.saved[addr - SAVED + 1]]) as i32
    }
    fn set_saved(&mut self, addr: usize, v: i32) {
        self.saved[addr - SAVED..addr - SAVED + 2].copy_from_slice(&(v as i16).to_le_bytes());
    }

    /// A word of a driver's statistics (`0x9861a`): challenge, head-to-head, league division and
    /// seasons, points, games.
    fn stat(&self, driver: i32, n: usize) -> i32 {
        self.saved_w(0x9861a + driver as usize * 12 + n * 2)
    }
    fn set_stat(&mut self, driver: i32, n: usize, v: i32) {
        self.set_saved(0x9861a + driver as usize * 12 + n * 2, v);
    }

    /// `save_game_data` (`0x1b0e4`).
    // mm2_fn 0x1b0e4
    async fn save_game(&mut self) {
        let on = (self.cd_volume != 0) as i32;
        for (at, v) in [(0x989fe, on), (0x98a02, self.cd_volume)] {
            self.set_saved(at, v);
            self.set_saved(at + 2, 0);
        }
        self.save("nvrfile", self.saved.clone()).await;
    }
}

#[cfg(test)]
mod tests;
