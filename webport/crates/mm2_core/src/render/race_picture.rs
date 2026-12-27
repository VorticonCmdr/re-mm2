//! The picture of a race: loads the graphics from the player's own files and turns the sprite
//! list of a tick into a frame, with the moving pattern, the start zoom and the palette.

// mm2_fn 0x18e25  load_common_sprites
// mm2_fn 0x18f3f  read_sprite_shapes
// mm2_fn 0x18f9a  load_track_sprites
// mm2_fn 0x19080  load_vehicle_sprites
// mm2_fn 0x10f16  the pattern half of draw_background
// mm2_fn 0x36db8  race_zoom_in
// mm2_fn 0x36eca  draw_scaled_frame
// mm2_fn 0x3df36  animate_water_palette
// mm2_fn 0x3e66f  draw_kitchen_platform (graphics)

use super::race_queue::{Facing, RaceQueue};
use super::raster::{self, RenderState, SpriteFrame};
use super::track_gfx;
use crate::fileio::pcx::{self, Picture};
use crate::kit::race::{Course, MAP_SIDE};
use crate::platform::{Assets, Framebuffer};
use crate::sim::race::Race;

/// From an address to its place in `_MM2_.EXE`, and from a pointer stored there.
const DATA: usize = 0x11200;
const POINTER_BASE: usize = 0x71200;

type Palette = [[u8; 3]; 256];

/// How a race is set up, as far as it changes the graphics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Setup {
    pub track: u16,
    pub players: u16,
    pub time_trial: bool,
    pub team_mode: bool,
}

pub struct RacePicture {
    state: RenderState,
    grfs: Picture,
    small: bool,
    /// `0x80705`, `0x80a05`: the palette on the screen and the one to fade in to, 0 to 63.
    now: Palette,
    target: Palette,
    /// `0x80d07`: steps of the fade done, 16 when over.
    fade: u8,
    /// The start zoom has not come yet (`Race::start_zoom`), so the screen is still black.
    waiting: bool,
    /// The step of the zoom.
    zooming: Option<u32>,
    /// `0xb33a0`: the frame that grows during the zoom, 16 pixels wider than the view. It stays
    /// there for the whole race.
    pub zoom_picture: Vec<u8>,
    /// `0x65d0c`: the camera of the last frame. It outlives a race, so the pattern of the next one
    /// starts somewhere else.
    pub shown_camera: (u32, u32),
    /// `0x7cd6c`: 20 water colours, for the rapids.
    water: Vec<u8>,
    /// `0x10b048`: the drawing of the platform on track 34, 160 wide.
    platform: Vec<u8>,
}

/// A NUL-terminated file name and a list of shape records, both behind pointers at `at`.
fn sheet_entry(exe: &[u8], at: usize) -> Option<(String, Vec<[i16; 5]>)> {
    let long = |at: usize| Some(u32::from_le_bytes(exe.get(at..at + 4)?.try_into().ok()?) as usize);
    let name = exe.get(long(at)?.checked_add(POINTER_BASE)?..)?;
    let name = &name[..name.iter().position(|&b| b == 0)?];
    let name = String::from_utf8_lossy(name).replace('\\', "/").to_uppercase();
    let mut records = Vec::new();
    for b in exe.get(long(at + 4)?.checked_add(POINTER_BASE)?..)?.chunks_exact(10) {
        let record = std::array::from_fn(|i| i16::from_le_bytes([b[2 * i], b[2 * i + 1]]));
        if record[0] == -1 {
            break;
        }
        records.push(record);
    }
    Some((name, records))
}

fn read_picture<A: Assets>(host: &A, name: &str) -> Option<Picture> {
    let bytes = host.read(name).or_else(|| host.read(&name.to_lowercase()))?;
    pcx::parse(&bytes).ok()
}

/// All sprite sheets of a race in one, and the shapes in the order of `sprite_shapes` (`0x7f680`):
/// common ones, vehicle, extra vehicle pictures, track.
/// `vehicle` replaces the vehicle's own picture.
fn load_sprites<A: Assets>(host: &A, exe: &[u8], setup: &Setup, vehicle: Option<&Picture>) -> Option<(Vec<u8>, Vec<SpriteFrame>)> {
    let track = setup.track as usize;
    let common = match setup.players {
        _ if setup.time_trial => 0x6090c,
        1 | 2 => 0x60900,
        _ if setup.team_mode => 0x60900,
        3 => 0x60918,
        _ => 0x60924,
    };
    let extra = match setup.track {
        0x13 | 0x1e | 0x32 => 0x60240,
        track if crate::host::track_water(track) => 0x60234,
        _ => 0x60228,
    };
    let own = 0x7ab4c + DATA + track * 4;
    let own = u32::from_le_bytes(exe.get(own..own + 4)?.try_into().ok()?) as usize;
    let mut entries = vec![common + DATA, 0x6024c + DATA + track * 16, extra + DATA];
    if own != 0 {
        entries.push(own + POINTER_BASE);
    }
    let (mut sheets, mut shapes) = (Vec::new(), Vec::new());
    for (n, entry) in entries.into_iter().enumerate() {
        let (name, records) = sheet_entry(exe, entry)?;
        let picture = match vehicle {
            Some(own) if n == 1 => own.clone(),
            _ => read_picture(host, &name)?,
        };
        let base = sheets.len() as u32;
        sheets.extend(track_gfx::build_sprite_sheet(&picture.pixels, picture.width as usize));
        shapes.extend(records.iter().map(|&[_, x, bank, width, height]| SpriteFrame {
            ptr: base + (x as u32) * 2 + (bank as u32) * 0xa00,
            width8: width as u8,
            height: (height * 8) as u8,
        }));
    }
    Some((sheets, shapes))
}

fn six_bits(palette: &Palette) -> Palette {
    palette.map(|colour| colour.map(|v| v >> 2))
}

impl RacePicture {
    /// `load_track` (`0x105fa`). `tiles` is the picture layer of the map. Without `_MM2_.EXE` or a
    /// sprite sheet there are no sprites; without the track's picture there is nothing to draw.
    pub fn load<A: Assets>(host: &A, setup: &Setup, tiles: &[u16], size: (u8, u8), view: (u16, u16)) -> Option<Self> {
        let files = crate::sim::track_table::track(setup.track)?;
        let grfs = read_picture(host, files.graphics)?;
        let exe = host.read("_MM2_.EXE").unwrap_or_default();
        let sprites = load_sprites(host, &exe, setup, None).unwrap_or_default();

        let mut target = six_bits(&grfs.palette);
        if setup.track == 14 {
            // 0x106c0
            if let Some(frosty) = read_picture(host, "GRFS/FROSTY.PCX") {
                target = six_bits(&frosty.palette);
            }
        }
        Some(Self::new(&exe, setup, grfs, target, sprites, tiles, size, view, files.small_scale != 0))
    }

    /// The same for a course of the construction kit (`build_course_track`, `0x2ddf4`).
    pub fn for_course<A: Assets>(host: &A, setup: &Setup, course: &Course, view: (u16, u16)) -> Option<Self> {
        let exe = host.read("_MM2_.EXE")?;
        let cars = Picture { width: 320, height: 240, pixels: course.vehicle_sheet(), palette: [[0; 3]; 256] };
        let sprites = load_sprites(host, &exe, setup, Some(&cars))?;
        let height = (course.pixels.len() / 320) as u16;
        let grfs = Picture { width: 320, height, pixels: course.pixels.clone(), palette: course.file_palette };
        let side = MAP_SIDE as u8;
        let mut race = Self::new(&exe, setup, grfs, course.palette, sprites, &course.picture, (side, side), view, false);
        if course.weather() == 3 {
            // 0x2dd4b: a storm makes everything a quarter darker, the team colours too.
            race.target = race.target.map(|c| c.map(|v| v - (v >> 2)));
        }
        Some(race)
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        exe: &[u8],
        setup: &Setup,
        grfs: Picture,
        mut target: Palette,
        (spr, frames): (Vec<u8>, Vec<SpriteFrame>),
        tiles: &[u16],
        size: (u8, u8),
        view: (u16, u16),
        small: bool,
    ) -> Self {
        target[0] = [0; 3];
        if setup.team_mode {
            // 0x127b1: two reds, two blues and so on, already 0 to 63.
            let team = exe.get(0x60aa8 + DATA..0x60ad8 + DATA).unwrap_or_default();
            for (colour, own) in target[128..].iter_mut().zip(team.chunks_exact(3)) {
                colour.copy_from_slice(own);
            }
        }
        let mut map = vec![0, size.0, 0, size.1];
        map.extend(tiles.iter().flat_map(|tile| tile.to_le_bytes()));
        let platform = match setup.track {
            34 => (0..0x60).flat_map(|y| grfs.pixels.get((1040 + y) * 320..(1040 + y) * 320 + 160)).flatten().copied().collect(),
            _ => Vec::new(),
        };
        RacePicture {
            small,
            state: RenderState {
                width: view.0 as usize,
                height: view.1 as usize,
                cx: 0,
                cy: 0,
                palette: grfs.palette,
                shadow: super::shadow::build_shadow_colours(&grfs.palette),
                frames,
                sprites: Vec::new(),
                spr,
                spr_base: 0,
                ptrbase: 0,
                tiles: track_gfx::build_tile_sheet(&grfs.pixels),
                map,
                vehicle_variant: track_gfx::vehicle_variant(setup.track as usize),
            },
            grfs,
            now: [[0; 3]; 256],
            target,
            fade: 16,
            waiting: true,
            zooming: None,
            zoom_picture: Vec::new(),
            shown_camera: (0, 0),
            water: exe.get(0x7cd6c + DATA..0x7cda8 + DATA).unwrap_or_default().to_vec(),
            platform,
        }
    }

    /// While the picture grows the race stands still.
    pub fn is_zooming(&self) -> bool {
        self.zooming.is_some()
    }

    /// A bonus race fades in without the zoom (`0x14a32`).
    pub fn skip_zoom(&mut self) {
        self.waiting = false;
        (self.now, self.fade) = ([[0; 3]; 256], 0);
    }

    /// Draw a tick that has just run. The background shows the map and the platform as they were
    /// before it.
    pub fn draw(&mut self, race: &Race, queue: &RaceQueue, fb: &mut Framebuffer) {
        let faded_in = self.fade == 16;
        self.fade_step();
        let cam = race.draw_camera;
        self.place(cam.x as u16 as u32, cam.y as u16 as u32, race);
        self.state.sprites.clone_from(&queue.list);
        let frame = self.render();
        if matches!(race.track, 43 | 44) && faded_in && !self.waiting {
            let at = race.track_code.vars[0] as usize * 3;
            for (from, first) in [(0, 3), (30, 10)] {
                if let Some(colours) = self.water.get(from + at..from + at + 15) {
                    for (now, new) in self.now[first..].iter_mut().zip(colours.chunks_exact(3)) {
                        now.copy_from_slice(new);
                    }
                }
            }
        }
        self.publish(&frame, fb);
        self.move_platform(race.track_code.vars[0]);
        if self.waiting && race.start_zoom == 0 {
            self.waiting = false;
            self.zooming = Some(0);
            self.zoom_picture = frame;
        }
    }

    /// One of the 16 steps of `race_zoom_in`: the last frame, scaled, under the panel in `queue`.
    pub fn draw_zoom(&mut self, queue: &RaceQueue, fb: &mut Framebuffer) {
        let Some(step) = self.zooming.take() else { return };
        self.fade_step();
        let mut frame = self.scaled(&self.zoom_picture, ((step as u64) << 28) + 1);
        self.state.sprites.clone_from(&queue.list);
        raster::draw_sprite_list(&self.state, &mut frame, true);
        self.publish(&frame, fb);
        if step == 0 {
            // 0x1d2a4: black, and 16 steps back to the full colours.
            self.now = [[0; 3]; 256];
            self.fade = 0;
        }
        if step < 15 {
            self.zooming = Some(step + 1);
        }
    }

    /// One tick of `fade_out` (`0x1d270`) on the last frame. True while there is something to see.
    pub fn fade_out(&mut self, fb: &mut Framebuffer) -> bool {
        for v in self.now.iter_mut().flatten() {
            *v = v.saturating_sub(4);
        }
        self.fade = 16;
        fb.palette = self.now;
        self.now.iter().flatten().any(|&v| v != 0)
    }

    /// Take over the picture layer after the track's code changed it.
    pub fn set_tiles(&mut self, tiles: &[u16]) {
        for (cell, tile) in self.state.map[4..].chunks_exact_mut(2).zip(tiles) {
            cell.copy_from_slice(&tile.to_le_bytes());
        }
    }

    /// `0x10e93`: camera and pattern. The pattern moves half as fast as the floor.
    fn place(&mut self, x: u32, y: u32, race: &Race) {
        let half = self.small as u32;
        let (shown_x, shown_y) = self.shown_camera;
        // 0x40583 and others: from their first tick on, the pattern of these tracks stays with the
        // floor. 0x14ac0: in these bonus races it does so from the start.
        let fixed = match race.track {
            25..=28 | 52 => race.race_frame != FIRST_FRAME,
            56 | 58 | 59 => true,
            _ => false,
        };
        if !fixed {
            let dx = (x >> half >> 1).wrapping_sub(shown_x >> 1);
            let dy = ((y >> 1).wrapping_sub(shown_y >> 1) as i32) >> half;
            raster::move_pattern(&mut self.state.tiles, dx, dy as u32);
        }
        (self.state.cx, self.state.cy) = (x >> half, y);
        self.shown_camera = (x >> half, y);
    }

    fn render(&self) -> Vec<u8> {
        raster::render_wide(&self.state, &self.grfs, self.small, true, true)
    }

    fn publish(&self, wide: &[u8], fb: &mut Framebuffer) {
        let frame = raster::crop(&self.state, wide);
        let n = frame.len().min(fb.pixels.len());
        fb.pixels[..n].copy_from_slice(&frame[..n]);
        fb.palette = self.now;
    }

    /// `0x1d325`
    fn fade_step(&mut self) {
        if self.fade < 16 {
            self.fade += 1;
            for (now, target) in self.now.iter_mut().flatten().zip(self.target.iter().flatten()) {
                *now = (*now + 4).min(*target);
            }
        }
    }

    /// `draw_scaled_frame`: `zoom` is a fraction of 2^32. Positions have 32 bits after the point.
    fn scaled(&self, source: &[u8], zoom: u64) -> Vec<u8> {
        let stride = self.state.width + 16;
        let (width, height) = (self.state.width as i64, self.state.height as i64);
        let fine = (self.state.cx & 15) as i64;
        const HALF: i64 = 1 << 31;
        let zoom = zoom as i64;
        let middle = (width + fine) / 2 - 1;
        let left = ((middle + 3) << 32) + HALF - (middle + 8) * zoom;
        let top = ((height / 2) << 32) + HALF - height / 2 * zoom;
        let mut out = vec![0; stride * self.state.height];
        for (row, line) in out.chunks_exact_mut(stride).enumerate() {
            let y = (top + row as i64 * zoom) >> 32;
            for (column, pixel) in line.iter_mut().enumerate() {
                let x = (left + (column as i64 + 5) * zoom) >> 32;
                *pixel = source.get((y * stride as i64 + x) as usize).copied().unwrap_or(0);
            }
        }
        out
    }

    /// The platform of track 34 is not a sprite: its drawing is copied into four tiles, shifted by
    /// the part of its position that tiles cannot show.
    fn move_platform(&mut self, x: u16) {
        if self.platform.is_empty() {
            return;
        }
        let shift = 0x20 - (x.wrapping_sub(0x2e0) & 0x1f) as usize;
        for (top, part) in [(816, 0), (912, 64)] {
            for y in 0..64 {
                let from = y * 160 + shift + part;
                let to = (top + y) * 320 + 256;
                if let (Some(to), Some(from)) = (self.grfs.pixels.get_mut(to..to + 64), self.platform.get(from..from + 64)) {
                    to.copy_from_slice(from);
                }
            }
        }
    }
}

/// `race_frame` in the first tick of a race: it starts at -4 (`0x149ab`).
const FIRST_FRAME: u32 = (-3i32) as u32;

/// Direction table for a queue, empty without the player's `_MM2_.EXE`.
pub fn facings<A: Assets>(host: &A, track: u16) -> Vec<Facing> {
    host.read("_MM2_.EXE").and_then(|exe| Facing::table(&exe, track)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any picture is one of colour 7 with a palette of 200, and there is no `_MM2_.EXE`.
    struct Files;
    impl Assets for Files {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            let mut file = vec![0; 128];
            (file[0], file[1], file[2], file[3], file[8], file[66]) = (10, 5, 1, 8, 3, 4);
            file.extend([7, 7, 7, 7, 12]);
            file.extend([200; 768]);
            path.ends_with("PCX").then_some(file)
        }
        fn exists(&self, _path: &str) -> bool {
            true
        }
    }

    #[test]
    fn the_screen_is_black_until_the_first_picture_grows() {
        let mut fb = Framebuffer::new(320, 224);
        let mut picture = RacePicture::load(&Files, &Setup::default(), &[0; 4], (2, 2), (320, 224)).unwrap();
        let (mut race, queue) = (Race::default(), RaceQueue::default());
        for step in [1, 2, 0] {
            race.start_zoom = step;
            assert!(!picture.is_zooming());
            picture.draw(&race, &queue, &mut fb);
            assert_eq!(fb.palette, [[0; 3]; 256]);
        }
        for step in 0..16u8 {
            assert!(picture.is_zooming());
            picture.draw_zoom(&queue, &mut fb);
            assert_eq!(fb.palette[1], [(4 * step).min(50); 3]);
        }
        assert!(!picture.is_zooming());
        picture.draw(&race, &queue, &mut fb);
        assert_eq!((fb.palette[0], fb.palette[1]), ([0; 3], [50; 3]));
        // 13 steps down from 50.
        assert_eq!((0..20).filter(|_| picture.fade_out(&mut fb)).count(), 12);
    }
}
