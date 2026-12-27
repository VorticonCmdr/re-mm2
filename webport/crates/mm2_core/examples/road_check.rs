//! The check of a road, for `tools/parity/kit/road.py`: reads the first 0x400 bytes of headers as
//! lines of hex; writes message, length, block, cursor and view.

use mm2_core::kit::course::{walk_route, Route};

fn main() {
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let header: Vec<u8> = (0..line.len() / 2).map(|i| u8::from_str_radix(&line[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let walk = walk_route(&header);
        let length = if let Route::Loop(n) = walk.route { n } else { 0xffff };
        match walk.fault() {
            Some(f) => println!("{} {length} {} {} {} {} {}", f.message, walk.block, f.cursor.0, f.cursor.1, f.view.0, f.view.1),
            None if walk.route == Route::NoStart => println!("0"),
            None => println!("3 {length}"),
        }
    }
}
