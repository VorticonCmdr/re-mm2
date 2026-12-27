//! The construction kit (`0x27140` to `0x2f660`), translated screen by screen.
//!
//! The original waits for the next frame in the middle of its routines. Here every routine is an
//! `async fn`, one frame ends at [`screen::Screen::tick`], and [`Runner::step`] continues the
//! routine once per frame. Files, sounds and races go through [`Shared`]; the texts, tables and
//! pictures come from the player's own files.

pub mod course;
pub mod courses;
mod disk;
mod graphics;
mod map;
mod menus;
pub mod race;
pub mod screen;
mod vehicle;

use crate::platform::InputState;
use course::Block;
use screen::Screen;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// What the kit asks of the host.
pub enum Ask {
    /// A file of the game.
    Asset(String),
    /// The numbers in the names of the course files in a folder: of the game (`None`) or of a drive.
    Courses(Option<u8>),
    /// A whole course file.
    Load(Option<u8>, [u8; 3]),
    Save(Option<u8>, [u8; 3], Vec<u8>),
    Delete([u8; 3]),
    /// Remove the ghosts and records of a course (`0x26d28`, `0x26d7c`).
    ForgetTimes([u8; 3]),
    /// What the DOS error handler reports about a drive (`0x984f4`): `0xffff` is no error.
    DriveError(u8),
    Race(Box<race::Course>),
    /// The settings that the game keeps outside the kit.
    Settings,
    /// Keep the chosen set of keys of the one-player game (`0x98a10`).
    KeepControls(u16),
    /// The kit has ended.
    Leave,
}

pub enum Reply {
    Bytes(Option<Vec<u8>>),
    Courses(Vec<[u8; 3]>),
    Done(bool),
    Error(u16),
    Settings(Settings),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    /// The race view (`0x82cc9`, `0x82ccb`).
    pub width: u16,
    pub height: u16,
    /// `0x98a10`.
    pub one_player_keys: u16,
}

/// Between the kit and its driver.
pub struct Exchange {
    pub input: InputState,
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
    /// 6 bits per colour.
    pub palette: [[u8; 3]; 256],
    pub sounds: Vec<u8>,
    /// `play_music` id, after `stop_sounds`.
    pub music: Option<u8>,
    /// `0x65d0c`: the camera of the map; a race places its pattern by it.
    pub shown_camera: Option<(u32, u32)>,
    /// The chosen course: its place in the list, its number and its name.
    pub chosen: Option<(u16, [u8; 3], [u8; 16])>,
    pub ask: Option<Ask>,
    pub reply: Option<Reply>,
}

pub type Shared = Rc<RefCell<Exchange>>;

/// Where the kit starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// NEW COURSE and EDIT COURSE of the kit's menu, which belongs to [`crate::front`].
    New,
    Edit,
    /// Choose a course to race on, first the one with this place in the list. It is in
    /// [`Exchange::chosen`] at the end.
    Choose(u16),
}

pub struct Kit {
    pub screen: Screen,
    /// The first `0x304c` bytes of the course file (`0xb0354`).
    header: Vec<u8>,
    /// The block pictures, 320 pixels wide (`[0x7f674] + 0x314`).
    block: Vec<u8>,
    /// The palette that came with them, 8 bits per colour.
    block_palette: [[u8; 3]; 256],
    /// Name being edited (`0x984f8`) and its length (`0x984c4`).
    name: [u8; 16],
    name_len: u16,
    /// Names, titles and number of the courses (`[0x7f67c]`, `0x984c0`), and the chosen one (`0x82b05`).
    numbers: Vec<[u8; 3]>,
    titles: Vec<[u8; 16]>,
    count: u16,
    chosen: u16,
    /// `0x80d39`: the last file could not be read or written.
    file_error: bool,
    /// `course_length` (`0x82cd9`).
    length: u16,
    /// Block to put down (`0x82cd7`).
    brush: Block,
    /// The pointer on the map (`car_x`, `car_y`) and the view.
    map_x: i16,
    map_y: i16,
    view_x: i16,
    view_y: i16,
    /// `construc\temp.jnk`: the course while others are shown or raced. The original writes a file.
    temp: Vec<u8>,
    /// The car being painted (`0xa6b4c`).
    car: Vec<u8>,
    /// Moving parts of the course preview: the logos (`0x82b19`) and the car (`0x984d8`).
    logos: [u16; 3],
    turn: u16,
}

impl std::ops::Deref for Kit {
    type Target = Screen;
    fn deref(&self) -> &Screen {
        &self.screen
    }
}
impl std::ops::DerefMut for Kit {
    fn deref_mut(&mut self) -> &mut Screen {
        &mut self.screen
    }
}

impl Kit {
    fn new(shared: Shared, exe: Vec<u8>) -> Kit {
        Kit {
            screen: Screen::new(shared, exe),
            header: vec![0; course::HEADER],
            block: vec![0; course::BLOCK_BYTES],
            block_palette: [[0; 3]; 256],
            name: [b' '; 16],
            name_len: 0,
            numbers: Vec::new(),
            titles: Vec::new(),
            count: 0,
            chosen: 0,
            file_error: false,
            length: 0,
            brush: 0,
            map_x: 0,
            map_y: 0,
            view_x: 0,
            view_y: 0,
            temp: Vec::new(),
            car: vec![0; course::CAR_BYTES],
            logos: [0; 3],
            turn: 0,
        }
    }
}

/// Runs the kit one frame at a time.
pub struct Runner {
    pub shared: Shared,
    kit: Pin<Box<dyn Future<Output = ()>>>,
}

impl Runner {
    /// `exe` is the player's `_MM2_.EXE`.
    pub fn new(exe: Vec<u8>, start: Start) -> Runner {
        let shared = Rc::new(RefCell::new(Exchange {
            input: InputState::default(),
            width: screen::WIDTH as u16,
            height: screen::HEIGHT as u16,
            pixels: vec![0; screen::WIDTH * screen::HEIGHT],
            palette: [[0; 3]; 256],
            sounds: Vec::new(),
            music: None,
            shown_camera: None,
            chosen: None,
            ask: None,
            reply: None,
        }));
        let mut kit = Kit::new(shared.clone(), exe);
        Runner { shared, kit: Box::pin(async move { kit.main(start).await }) }
    }

    /// Go on until the end of the frame or the next question to the host.
    pub fn step(&mut self) -> Option<Ask> {
        let mut context = Context::from_waker(Waker::noop());
        match self.kit.as_mut().poll(&mut context) {
            Poll::Pending => self.shared.borrow_mut().ask.take(),
            Poll::Ready(()) => Some(Ask::Leave),
        }
    }
}
