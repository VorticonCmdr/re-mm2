//! VEHICLE: choosing one of ten cars, painting it, and the 15 pictures a race needs of it.

use super::course::*;
use super::menus::{ARROW_SHEET, BACKGROUND, FONT, PLAIN_PICTURE};
use super::screen::*;
use super::Kit;

/// A car picture is 24 × 24.
const CAR: usize = 24;
/// Ten cars to choose from: arrows and a small pointer, then the cars.
const CHOOSER_SHEETS: [usize; 2] = [0x64ce8, 0x64cfa];
/// Pointer, the car (shape 1), the turned car (shape 2), the colours.
const PAINT_SHEET: usize = 0x64c54;
const PAINTED: usize = 0x100;
const TURNED: usize = PAINTED + CAR_BYTES;
/// Colour of each of the eight buttons.
const COLOURS: usize = 0x64cdc;
/// For each of 32 directions: how to turn, the shift in x and y, the kind of sprite.
const TURNS: usize = 0x7912c;
/// Pixels of the turned car that no other pixel may replace.
const KEPT: u8 = 0x9c;

impl Kit {
    // mm2_fn 0x2a9a5  editor_vehicle
    pub(super) async fn vehicle(&mut self) {
        let has_car = self.header[CARS..CARS + CAR_BYTES].iter().any(|&b| b != 0);
        if has_car && self.ask_vehicle().await {
            self.car = self.header[CARS..CARS + CAR_BYTES].to_vec();
        } else {
            self.choose_vehicle().await;
        }
        self.paint_vehicle().await;
    }

    // mm2_fn 0x2b7ad  ask_vehicle_graphics
    /// CURRENT VEHICLE or new; true for the current one.
    async fn ask_vehicle(&mut self) -> bool {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&[ARROW_SHEET]).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(PLAIN_PICTURE).await;
        for page in [0, 2] {
            self.page = page;
            self.font_size = 2;
            self.draw_text(0x64d54);
            self.draw_text(0x64d6e);
        }
        self.page = 0;
        self.begin_menu(0xb6, 0xfe);
        self.blank_palette();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            let step = self.check_menu_select();
            let at = self.move_menu_cursor(step, 2, 0);
            // mm2_fn 0x2b892  draw_vehicle_arrow
            let far = if self.selection == 0 { 0xc2 } else { 0xaa };
            self.draw_right_arrow(at, far);
            self.draw_text_at(0x62216, 0xc3, 9);
            if self.selected {
                return self.selection == 0;
            }
            self.keep_keys();
        }
    }

    // mm2_fn 0x2b53a  choose_new_vehicle
    async fn choose_vehicle(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&CHOOSER_SHEETS).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(0x643b4).await;
        self.begin_menu(0xb6, 0xfe);
        self.blank_palette();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input_10();
            self.choose_car_input();
            self.draw_text_at(0x643e3, 0xc2, 0xca);
            if self.selected {
                break;
            }
            self.keep_keys();
        }
        let from = 0x100 + self.selection as usize * CAR_BYTES;
        self.car = self.sheet.pixels[from..from + CAR_BYTES].to_vec();
    }

    // mm2_fn 0x2b630  choose_car_input
    /// Move in two rows of five.
    pub(super) fn choose_car_input(&mut self) {
        if self.is_new(SELECT) {
            self.play_sound(SOUND_SELECT);
            self.selected = true;
            return;
        }
        for (key, by) in [(UP, -5), (DOWN, 5), (LEFT, -1), (RIGHT, 1)] {
            if self.is_new(key) {
                self.play_sound(SOUND_MOVE);
                self.selection = (self.selection as i16 + by).rem_euclid(10) as u16;
                break;
            }
        }
        let (x, swing) = self.swing();
        let x = x + self.selection % 5 * 40;
        let y = self.cursor_y + self.selection / 5 * 0x28;
        self.queue(x, y, 0, 0);
        self.draw_right_arrow((x, y, swing), 0x2c);
    }

    /// The paint screen (`0x2a9e4`).
    async fn paint_vehicle(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&[PAINT_SHEET]).await;
        let car = self.car.clone();
        self.sheet.pixels[PAINTED..PAINTED + CAR_BYTES].copy_from_slice(&car);
        self.load_background(BACKGROUND).await;
        self.load_picture(0x643a0).await;
        self.keep_keys();
        self.selected = false;
        // `0x80d25`, `0x80d23`.
        let mut turn = 0;
        let mut colour = 0;
        self.blank_palette();
        self.draw_car_enlarged();
        loop {
            self.menu_frame().await;
            self.read_mouse();
            if self.mouse_left {
                self.keys |= SELECT;
            }
            self.cursor_x = self.mouse_x + 2;
            self.cursor_y = self.mouse_y + 2;
            // mm2_fn 0x2b18c  move_vehicle_pointer
            self.move_pointer(2);
            self.queue(0x11a, 0xf8 + colour * 8, 0xc, 0);
            self.paint_car(colour);
            self.queue(0x138, 0x108, 1, 0);
            let at = TURNS + turn * 8;
            let (dx, dy, kind) = (self.exe.word(at + 2), self.exe.word(at + 4), self.exe.word(at + 6));
            self.queue(0x15c + dx, 0x104 + dy, 2, kind);
            self.rotate_car(turn);
            if self.menu_tick & 3 == 0 {
                turn = (turn + 1) & 0x1f;
            }
            self.draw_text_at(0x643c8, 0xc2, 0xc9);
            if self.keys & SELECT != 0 {
                let (x, y) = (self.cursor_x, self.cursor_y);
                if (0x9c..=0xa4).contains(&x) && (0x7b..=0xc2).contains(&y) {
                    colour = (y - 0x7b) >> 3;
                }
                if (0xbd..=0xc8).contains(&y) {
                    if (0xb5..=0xd0).contains(&x) {
                        self.make_car_pictures();
                        return;
                    }
                    if (0xdd..=0xf8).contains(&x) {
                        return;
                    }
                }
            }
            self.keep_keys();
        }
    }

    // mm2_fn 0x2aebb  paint_car_pixel
    /// Paint under the pointer and at the mirrored place.
    fn paint_car(&mut self, colour: u16) {
        let x = (self.cursor_x & !3) + 0x7c;
        let y = (self.cursor_y & !3) + 0x7c;
        if x <= 0xbc || x >= 0x10c || y <= 0xec || y >= 0x148 {
            return;
        }
        for x in [x, 0xe4 * 2 - x] {
            self.queue(x, y, colour + 3, 0);
            if self.keys & SELECT != 0 {
                self.draw_car_pixel(colour + 3, x - 0x80, y - 0x80);
                let col = ((x - 0x7c - 0x40) >> 2) as usize + 2;
                let row = ((y - 0x7c - 0x70) >> 2) as usize;
                let value = self.exe.byte(COLOURS + colour as usize);
                self.sheet.pixels[PAINTED + row * CAR + col] = value;
            }
        }
    }

    // mm2_fn 0x2b063  draw_car_pixel
    /// Colour 5 is the frame and stays.
    fn draw_car_pixel(&mut self, shape: u16, x: u16, y: u16) {
        self.draw_over(shape, x, y, |old| old != 5);
    }

    // mm2_fn 0x2b4c0  draw_car_enlarged
    fn draw_car_enlarged(&mut self) {
        for row in 0..22 {
            for col in 0..19 {
                let shape = match self.sheet.pixels[PAINTED + 0x1b + row * CAR + col] {
                    c @ 0x80..=0x84 => c - 0x7d,
                    c @ 0x9c..=0xa0 => c - 0x95,
                    _ => continue,
                };
                self.draw_car_pixel(shape as u16, 0x40 + col as u16 * 4, 0x70 + row as u16 * 4);
            }
        }
    }

    fn painted(&self) -> &[u8] {
        &self.sheet.pixels[PAINTED..PAINTED + CAR_BYTES]
    }

    fn turned_car(&mut self) -> &mut [u8] {
        &mut self.sheet.pixels[TURNED..TURNED + CAR_BYTES]
    }

    // mm2_fn 0x2b1ff  rotate_car
    fn rotate_car(&mut self, turn: usize) {
        let how = self.exe.word(TURNS + turn * 8);
        const TABLES: [usize; 4] = [0x64430, 0x64656, 0x64862, 0x64a5a];
        let car = self.painted().to_vec();
        let mut out = match how {
            1..=4 => self.rotate_by_table(&car, TABLES[how as usize - 1]),
            5..=7 => self.rotate_by_table(&car, TABLES[7 - how as usize]),
            8 => quarter_turn(&car),
            _ => car,
        };
        if (5..=7).contains(&how) {
            // 0x2b2fc: past an eighth turn the picture is turned by a quarter and mirrored.
            out = quarter_turn(&out);
            mirror_y(&mut out);
        }
        self.turned_car().copy_from_slice(&out);
    }

    // mm2_fn 0x2b366  rotate_car_table
    /// The table has the targets of the pixels of one quarter; the other three follow from it.
    /// It is a list of x, y pairs, ended by `ff` for each pixel.
    fn rotate_by_table(&self, car: &[u8], table: usize) -> Vec<u8> {
        let mut out = vec![0; CAR_BYTES];
        for quarter in 0..4 {
            let mut at = table;
            for a in 0..12 {
                for b in 0..12 {
                    let from = match quarter {
                        0 => a * CAR + b,
                        1 => b * CAR + (23 - a),
                        2 => (23 - a) * CAR + (23 - b),
                        _ => (23 - b) * CAR + a,
                    };
                    loop {
                        let x = self.exe.byte(at) as usize;
                        at += 1;
                        if x == 0xff {
                            break;
                        }
                        let y = self.exe.byte(at) as usize;
                        at += 1;
                        let to = match quarter {
                            0 => y * CAR + x,
                            1 => x * CAR + (23 - y),
                            2 => (23 - y) * CAR + (23 - x),
                            _ => (23 - x) * CAR + y,
                        };
                        if out[to] != KEPT {
                            out[to] = car[from];
                        }
                    }
                }
            }
        }
        out
    }

    // mm2_fn 0x2abee  make_car_pictures
    /// The car itself, 8 turns, and 6 pictures of a crash that get smaller.
    fn make_car_pictures(&mut self) {
        let mut pictures = self.painted().to_vec();
        for turn in 1..=8 {
            self.rotate_car(turn);
            pictures.extend_from_slice(self.turned_car());
        }
        // The turn, whether it is mirrored in y and x, and the lines to take out.
        let crash: [(usize, bool, bool, &[usize]); 6] = [
            (4, false, false, &[]),
            (8, false, false, &[8, 16]),
            (4, true, false, &[3, 9, 15, 21]),
            (0, true, false, &[2, 6, 10, 14, 18, 22]),
            (4, true, true, &[1, 4, 7, 10, 13, 16, 19, 22]),
            (8, false, true, &[1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23]),
        ];
        for (turn, in_y, in_x, lines) in crash {
            self.rotate_car(turn);
            let car = self.turned_car();
            if in_y {
                mirror_y(car);
            }
            if in_x {
                mirror_x(car);
            }
            for &line in lines {
                remove_line(car, line);
            }
            pictures.extend_from_slice(car);
        }
        self.header[CARS..CARS + pictures.len()].copy_from_slice(&pictures);
    }
}

fn quarter_turn(car: &[u8]) -> Vec<u8> {
    let mut out = vec![0; CAR_BYTES];
    for (i, &p) in car.iter().enumerate() {
        out[i % CAR * CAR + 23 - i / CAR] = p;
    }
    out
}

// mm2_fn 0x2ad66  mirror_car_x
fn mirror_x(car: &mut [u8]) {
    car.chunks_exact_mut(CAR).for_each(<[u8]>::reverse);
}

// mm2_fn 0x2ad90  mirror_car_y
fn mirror_y(car: &mut [u8]) {
    for row in 0..CAR / 2 {
        for col in 0..CAR {
            car.swap(row * CAR + col, (23 - row) * CAR + col);
        }
    }
}

// mm2_fn 0x2adb7  remove_car_line
/// Take out one row and one column; the rest moves towards the middle.
fn remove_line(car: &mut [u8], line: usize) {
    if line >= 12 {
        // 0x2adef copies one line too many: the last row takes the bytes behind the picture, and is
        // cleared after that.
        car.copy_within((line + 1) * CAR.., line * CAR);
        car[23 * CAR..].fill(0);
        for row in car.chunks_exact_mut(CAR) {
            row.copy_within(line + 1.., line);
            row[23] = 0;
        }
    } else {
        car.copy_within(..line * CAR, CAR);
        car[..CAR].fill(0);
        for row in car.chunks_exact_mut(CAR) {
            row.copy_within(..line, 1);
            row[0] = 0;
        }
    }
}
