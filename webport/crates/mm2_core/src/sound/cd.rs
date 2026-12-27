//! CD-audio music, ported from the byte-exact reference
//! `docs/tools/compiler/recreated/cd.cpp` (the MSCDEX CD-ROM audio-control module at
//! `0x42e60`+) and `cdwrap.cpp`, plus the game-facing wrappers `cd_play_track2..6` /
//! `cd_set_game_volume` / `cd_stop_music` / `cd_pause_music` / `cd_resume_music` from
//! `docs/tools/compiler/recreated/game0.c` + `game2.c`.
//!
//! The original drives a real CD-ROM drive through MSCDEX: every request is handed to
//! INT 2F AX=1510 via a DPMI simulate-real-mode-interrupt call (`cd_send_request`,
//! `0x42e60`). That hardware poke is REPLACE-BY-PLATFORM — in a browser the host plays
//! the CD track from user-supplied audio — so it is modelled here as the [`CdDevice`]
//! trait seam. Everything that is device-independent is ported faithfully: the MSF↔sector
//! math (`cd_split_msf` / `cd_msf_to_sector`), the MSCDEX request-header construction, the
//! volume read/modify/write, and the track / stop / pause bookkeeping.
//!
//! See `docs/sound.md` "CD music": the game uses audio tracks 2..6; a race plays
//! `(track_number % 5) + 2`; volume is off / `0x50` / `0xa0` / `0xff`; each track plays
//! once, and positions are kept as **sector numbers**, not minutes/seconds.
//!
//! Buffer layouts and field offsets match the DOS MSCDEX "device request header": byte 0
//! is the header length, byte 1 the subunit, byte 2 the command code, bytes 3..5 the
//! status word the driver writes back, and (for play) bytes 14..18 the start sector and
//! 18..22 the sector count. All multi-byte fields are little-endian (x86).

/// Little-endian i32 write into a request buffer at `off` (`*(int *)(buf + off) = v`).
fn put_i32(buf: &mut [u8], off: usize, v: i32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

/// Little-endian i32 read (`*(int *)(buf + off)`).
fn get_i32(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Little-endian u16 read (`*(short *)(buf + off)`), used for the status word.
fn get_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

// ---------------------------------------------------------------------------
// Portable MSF / sector math (no device involved).
// ---------------------------------------------------------------------------

/// Three bytes of a packed Red Book MSF address (minutes, seconds, frames).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Msf {
    pub m: u8,
    pub s: u8,
    pub f: u8,
}

/// `cd_split_msf` — unpack a 24-bit packed MSF address into its three bytes.
///
/// ```text
/// f = a & 0xff ; s = (a >> 8) & 0xff ; m = (a >> 16) & 0xff
/// ```
// mm2_fn 0x42f00
// recreated: cd.cpp (f42f00)
pub fn cd_split_msf(a: u32) -> Msf {
    Msf {
        f: (a & 0xff) as u8,
        s: ((a & 0xff00) >> 8) as u8,
        m: ((a & 0xff_0000) >> 16) as u8,
    }
}

/// `cd_msf_to_sector` — logical block (sector) number of a packed MSF address.
///
/// `sector = m*4500 + s*75 + f - 150`. There are 75 frames per second and the subtracted
/// 150 is the standard 2-second (150-frame) pregap, so MSF `00:02:00` maps to sector 0.
// mm2_fn 0x42f30
// recreated: cd.cpp (f42f30)
pub fn cd_msf_to_sector(a: u32) -> i32 {
    let msf = cd_split_msf(a);
    // All arithmetic is integer; promote to i32 to match the C `int` result.
    (msf.m as i32) * 4500 + (msf.s as i32) * 75 + (msf.f as i32) - 150
}

// ---------------------------------------------------------------------------
// The hardware seam.
// ---------------------------------------------------------------------------

/// The REPLACE-BY-PLATFORM MSCDEX dispatch, standing in for `cd_send_request`
/// (`0x42e60`, INT 2F AX=1510 through DPMI). The original builds a device request header
/// in DOS memory, hands its real-mode far pointer to the driver, and spins until the
/// driver sets the "done" bit (`0x100`) in the status word at header offset 3.
///
/// In the port the request header (`req`) and its IOCTL control-block buffer (`data`) are
/// passed directly instead of as real-mode addresses — the far-pointer field the original
/// writes at `req[14..18]` (`real_far_pointer`, `0x42fa0`) has no portable meaning. The
/// implementor plays / stops / queries the host's audio and returns the 16-bit status
/// word the driver would have written back.
///
/// `data` is empty for play (`req[2] == 0x84`) and stop (`req[2] == 0x85`), which carry
/// everything in the header; for an IOCTL it is the control block, whose first byte is the
/// subfunction (1 = read head position, 3 = write volume, 4 = read volume, 10 = read disc
/// info, 11 = read track info). An IOCTL read fills `data`; an IOCTL write consumes it.
pub trait CdDevice {
    // mm2_fn 0x42e60  cd_send_request  (INT 2F AX=1510 — REPLACE-BY-PLATFORM)
    fn send_request(&mut self, req: &[u8], data: &mut [u8]) -> u16;
}

// MSCDEX request-header command codes.
const CMD_IOCTL_READ: u8 = 3;
const CMD_IOCTL_WRITE: u8 = 0xc;
const CMD_PLAY_AUDIO: u8 = 0x84;
const CMD_STOP_AUDIO: u8 = 0x85;

/// Status-word bit the drive sets when it is "busy" playing. `cd_play_range` spins until it
/// is set; `cd_stop_play` spins until it is clear (see `docs/sound.md` — neither loop has a
/// limit, which is one of the documented freeze bugs).
const STAT_BUSY: u16 = 0x200;

// ---------------------------------------------------------------------------
// The CD device library (cd.cpp), device-independent half.
// ---------------------------------------------------------------------------

/// State of the CD-audio module (`module cd`), holding the DOS request/data buffers as
/// fixed arrays (sizes from `cd_init`, `0x43630`) and the player bookkeeping globals. The
/// hardware is reached through the [`CdDevice`] `D`.
pub struct Cd<D: CdDevice> {
    dev: D,

    // Request headers (sizes from cd_alloc_dos_memory calls in cd_init).
    rq: [u8; 0x1e],
    rpos: [u8; 6],
    rdisc: [u8; 0x1a],
    dbuf: [u8; 7],
    rtrk: [u8; 7],
    rlock: [u8; 2],
    rplay: [u8; 0x16],
    rstop: [u8; 0xd],
    rv: [u8; 9],

    /// Subunit index (`cd_set_subunit`, `0x437c0`). Byte 1 of every request header.
    drive: i32,

    /// Last driver status word (`stat`, `0x17f0d3`).
    pub stat: u16,

    // Disc table of contents (filled by cd_read_disc_info).
    pub first: u8,
    pub last: u8,
    pub lo_m: u8,
    pub lo_s: u8,
    pub lo_f: u8,
    pub leadout: i32,
    pub discinfo: [u8; 6],

    // Current track info (filled by cd_read_track_info).
    pub tstart: i32,
    pub trackno: i16,
    pub ctrl: u8,

    // Player state.
    /// `g110` (`0x17f110`): a track is playing.
    pub playing: bool,
    /// `g114` (`0x17f114`): playback is paused.
    pub paused: bool,
    /// `play_end` (`0x17f118`): end sector of the current track.
    pub play_end: i32,
    /// `pause_pos` (`0x7d248`): stored position at pause time.
    pub pause_pos: i32,
    /// `play_start` (`0x7d24c`): start sector of the current track; `-1` until first play.
    pub play_start: i32,
}

impl<D: CdDevice> Cd<D> {
    /// Fresh module state. Mirrors the post-`cd_init` globals: `play_start = -1`, nothing
    /// playing. Buffers start zeroed, as DOS-allocated memory does here.
    pub fn new(dev: D) -> Self {
        Cd {
            dev,
            rq: [0; 0x1e],
            rpos: [0; 6],
            rdisc: [0; 0x1a],
            dbuf: [0; 7],
            rtrk: [0; 7],
            rlock: [0; 2],
            rplay: [0; 0x16],
            rstop: [0; 0xd],
            rv: [0; 9],
            drive: 0,
            stat: 0,
            first: 0,
            last: 0,
            lo_m: 0,
            lo_s: 0,
            lo_f: 0,
            leadout: 0,
            discinfo: [0; 6],
            tstart: 0,
            trackno: 0,
            ctrl: 0,
            playing: false,
            paused: false,
            play_end: 0,
            pause_pos: 0,
            play_start: -1,
        }
    }

    pub fn device_mut(&mut self) -> &mut D {
        &mut self.dev
    }

    /// Borrow the device (tests inspect their spy through this).
    pub fn device(&self) -> &D {
        &self.dev
    }

    /// `cd_get_position` — current head position as a sector number.
    ///
    /// The original builds an IOCTL-read request pointing at `rpos`, whose control block
    /// asks for the head location in HSG (sector) addressing (`rpos[0] = 1; rpos[1] = 0`),
    /// then returns `*(int *)(rpos + 2)`.
    // mm2_fn 0x42fb0
    // recreated: cd.cpp (f42fb0)
    pub fn cd_get_position(&mut self) -> i32 {
        self.rq[0] = 0x1e;
        self.rq[1] = self.drive as u8;
        self.rq[2] = CMD_IOCTL_READ;
        // Portable header fields; the far pointer the original writes at rq[14..18] is the
        // seam (the data buffer is passed directly instead).
        self.rq[13] = 0;
        put_i32(&mut self.rq, 22, 0);
        self.rq[20] = self.rq[22];
        self.rq[21] = self.rq[23];
        self.rq[13] = self.rq[20];
        self.rq[18] = 6;
        self.rq[19] = 0;
        self.rpos[0] = 1;
        self.rpos[1] = 0;
        self.stat = self.dev.send_request(&self.rq, &mut self.rpos);
        self.rq[3..5].copy_from_slice(&self.stat.to_le_bytes());
        get_i32(&self.rpos, 2)
    }

    /// `cd_read_volume` — read the 9-byte MSCDEX volume control block into `out`.
    // mm2_fn 0x43050
    // recreated: cd.cpp (f43050)
    pub fn cd_read_volume(&mut self, out: &mut [u8; 9]) {
        self.rv[0] = 4;
        self.rq[0] = 0x1e;
        self.rq[1] = self.drive as u8;
        self.rq[2] = CMD_IOCTL_READ;
        self.rq[13] = 0;
        put_i32(&mut self.rq, 22, 0);
        self.rq[20] = self.rq[22];
        self.rq[21] = self.rq[23];
        self.rq[13] = self.rq[20];
        self.rq[18] = 9;
        self.rq[19] = 0;
        self.stat = self.dev.send_request(&self.rq, &mut self.rv);
        self.rq[3..5].copy_from_slice(&self.stat.to_le_bytes());
        out.copy_from_slice(&self.rv);
    }

    /// `cd_write_volume` — write a 9-byte MSCDEX volume control block.
    // mm2_fn 0x43100
    // recreated: cd.cpp (f43100)
    pub fn cd_write_volume(&mut self, inp: &[u8; 9]) {
        self.rv.copy_from_slice(inp);
        self.rv[0] = 3;
        self.rq[0] = 0x1e;
        self.rq[1] = self.drive as u8;
        self.rq[2] = CMD_IOCTL_WRITE;
        self.rq[13] = 0;
        put_i32(&mut self.rq, 22, 0);
        self.rq[20] = self.rq[22];
        self.rq[21] = self.rq[23];
        self.rq[13] = self.rq[20];
        self.rq[18] = 9;
        self.rq[19] = 0;
        self.stat = self.dev.send_request(&self.rq, &mut self.rv);
        self.rq[3..5].copy_from_slice(&self.stat.to_le_bytes());
    }

    /// `cd_read_disc_info` — read the table of contents: first/last track and lead-out.
    // mm2_fn 0x431b0
    // recreated: cd.cpp (f431b0)
    pub fn cd_read_disc_info(&mut self) {
        self.rdisc[0] = 0x1a;
        self.rdisc[1] = self.drive as u8;
        self.rdisc[2] = CMD_IOCTL_READ;
        self.rdisc[13] = 0;
        self.rdisc[20] = 0;
        self.rdisc[21] = 0;
        put_i32(&mut self.rdisc, 22, 0);
        self.rdisc[18] = 7;
        self.rdisc[19] = 0;
        self.dbuf[0] = 10;
        self.stat = self.dev.send_request(&self.rdisc, &mut self.dbuf);
        self.discinfo.copy_from_slice(&self.dbuf[1..7]);
        self.first = self.dbuf[1];
        self.last = self.dbuf[2];
        let leadout_msf = get_i32(&self.dbuf, 3) as u32;
        let msf = cd_split_msf(leadout_msf);
        self.lo_m = msf.m;
        self.lo_s = msf.s;
        self.lo_f = msf.f;
        self.leadout = cd_msf_to_sector(leadout_msf);
        self.stat = get_u16(&self.rdisc, 3);
        self.rdisc[3..5].copy_from_slice(&self.stat.to_le_bytes());
    }

    /// `cd_read_track_info` — start sector and control byte of one audio track.
    // mm2_fn 0x432a0
    // recreated: cd.cpp (f432a0)
    pub fn cd_read_track_info(&mut self, track: i16) {
        self.rq[0] = 0x1e;
        self.rq[1] = self.drive as u8;
        self.rq[2] = CMD_IOCTL_READ;
        self.rq[13] = 0;
        put_i32(&mut self.rq, 22, 0);
        self.rq[20] = self.rq[22];
        self.rq[21] = self.rq[23];
        self.rq[13] = self.rq[20];
        self.rq[18] = 7;
        self.rq[19] = 0;
        self.rtrk[0] = 0xb;
        self.rtrk[1] = track as u8;
        self.stat = self.dev.send_request(&self.rq, &mut self.rtrk);
        self.rq[3..5].copy_from_slice(&self.stat.to_le_bytes());
        self.tstart = cd_msf_to_sector(get_i32(&self.rtrk, 2) as u32);
        self.trackno = track;
        self.ctrl = self.rtrk[6] & 0xd0;
    }

    /// `cd_request_play` — one "play audio" request: start sector `a`, `b - a` sectors.
    // mm2_fn 0x43370
    // recreated: cd.cpp (f43370)
    pub fn cd_request_play(&mut self, a: i32, b: i32) {
        self.rplay[0] = 0x16;
        self.rplay[1] = self.drive as u8;
        self.rplay[2] = CMD_PLAY_AUDIO;
        self.rplay[13] = 0;
        put_i32(&mut self.rplay, 14, a);
        put_i32(&mut self.rplay, 18, b - a);
        let mut empty: [u8; 0] = [];
        self.stat = self.dev.send_request(&self.rplay, &mut empty);
        self.rplay[3..5].copy_from_slice(&self.stat.to_le_bytes());
    }

    /// `cd_request_stop` — one "stop audio" request.
    // mm2_fn 0x433d0
    // recreated: cd.cpp (f433d0)
    pub fn cd_request_stop(&mut self) {
        self.rstop[0] = 0xd;
        self.rstop[1] = self.drive as u8;
        self.rstop[2] = CMD_STOP_AUDIO;
        let mut empty: [u8; 0] = [];
        self.stat = self.dev.send_request(&self.rstop, &mut empty);
        self.rstop[3..5].copy_from_slice(&self.stat.to_le_bytes());
    }

    /// `cd_play_range` — resend "play audio" until the drive reports busy (`0x200`).
    ///
    /// Faithful to the original, this has **no iteration limit**: a drive that never
    /// reports busy (e.g. asked to play 0 sectors) hangs here forever — one of the
    /// documented freeze bugs (`docs/sound.md`). The [`CdDevice`] controls the status, so
    /// a test spy must set `0x200` for the loop to terminate.
    // mm2_fn 0x43410
    // recreated: cd.cpp (f43410)
    pub fn cd_play_range(&mut self, a: i32, b: i32) {
        loop {
            self.cd_request_play(a, b);
            if self.stat & STAT_BUSY != 0 {
                break;
            }
        }
    }

    /// `cd_stop_play` — resend "stop audio" until the drive is no longer busy. Also
    /// unbounded in the original.
    // mm2_fn 0x43440
    // recreated: cd.cpp (f43440)
    pub fn cd_stop_play(&mut self) {
        loop {
            self.cd_request_stop();
            if self.stat & STAT_BUSY == 0 {
                break;
            }
        }
    }

    /// `cd_lock_door` — lock (1) or unlock (0) the drive door via an IOCTL-write.
    // mm2_fn 0x43510
    // recreated: cd.cpp (f43510)
    pub fn cd_lock_door(&mut self, lock: u8) {
        self.rq[0] = 0x1e;
        self.rq[1] = self.drive as u8;
        self.rq[2] = CMD_IOCTL_WRITE;
        self.rq[13] = 0;
        self.rq[18] = 2;
        self.rq[19] = 0;
        self.rlock[0] = 1;
        self.rlock[1] = lock;
        self.stat = self.dev.send_request(&self.rq, &mut self.rlock);
        self.rq[3..5].copy_from_slice(&self.stat.to_le_bytes());
    }

    /// `cd_read_disc_info_retry` — read the TOC, retrying on the `0x8102` "not ready"
    /// status up to 500 times; on success, clamp a disc with more than 30 tracks to 35.
    // mm2_fn 0x43590
    // recreated: cd.cpp (f43590)
    pub fn cd_read_disc_info_retry(&mut self) -> bool {
        let mut n = 0;
        loop {
            self.cd_read_disc_info();
            n += 1;
            if !(self.stat == 0x8102 && n < 500) {
                break;
            }
        }
        if n == 500 {
            return false;
        }
        if self.last > 30 {
            self.last = 35;
        }
        true
    }

    /// `cd_play_track` — play one audio track once, from its start to the next track's
    /// start (or the lead-out for the last track). Returns false for a missing/data track
    /// or an unreadable TOC. Locks the door while playing.
    // mm2_fn 0x437e0
    // recreated: cd.cpp (f437e0)
    pub fn cd_play_track(&mut self, track: i32) -> bool {
        self.cd_stop();
        self.playing = false;
        self.paused = false;
        if !self.cd_read_disc_info_retry() {
            return false;
        }
        if track < self.first as i32 || track > self.last as i32 {
            return false;
        }
        self.cd_read_track_info(track as i16);
        if self.ctrl == 0x40 {
            // Data track, not audio.
            return false;
        }
        self.play_start = self.tstart;
        if track + 1 > self.last as i32 {
            self.play_end = self.leadout;
        } else {
            self.cd_read_track_info((track + 1) as i16);
            self.play_end = self.tstart;
            self.cd_read_track_info(track as i16);
        }
        self.cd_lock_door(1);
        self.cd_play_range(self.play_start, self.play_end);
        self.playing = true;
        true
    }

    /// `cd_pause` — remember the current position and stop the drive.
    ///
    /// Pausing after the track has already ended stores the end position; resuming then
    /// asks to play 0 sectors and hangs — a documented freeze bug (`docs/sound.md`).
    // mm2_fn 0x438f0
    // recreated: cd.cpp (f438f0)
    pub fn cd_pause(&mut self) {
        if self.playing && !self.paused {
            self.pause_pos = self.cd_get_position();
            self.cd_stop_play();
        }
        self.paused = true;
    }

    /// `cd_resume` — play from the stored pause position to the end of the track.
    // mm2_fn 0x43920
    // recreated: cd.cpp (f43920)
    pub fn cd_resume(&mut self) {
        if self.playing && self.paused {
            self.cd_play_range(self.pause_pos, self.play_end);
        }
        self.paused = false;
    }

    /// `cd_stop` — stop the drive, unlock the door, clear the player state.
    // mm2_fn 0x43950
    // recreated: cd.cpp (f43950)
    pub fn cd_stop(&mut self) {
        self.cd_stop_play();
        self.cd_lock_door(0);
        self.playing = false;
        self.paused = false;
    }

    /// `cd_set_volume` — clamp to 0..=255 and write it to both output channels (bytes 2
    /// and 4 of the volume control block), preserving the other fields.
    // mm2_fn 0x43970
    // recreated: cd.cpp (f43970)
    pub fn cd_set_volume(&mut self, v: i32) {
        let v = v.clamp(0, 255) as u8;
        let mut b = [0u8; 9];
        self.cd_read_volume(&mut b);
        b[2] = v;
        b[4] = v;
        self.cd_write_volume(&b);
    }

}

// ---------------------------------------------------------------------------
// Game-facing wrappers (game0.c / game2.c).
// ---------------------------------------------------------------------------

/// The CD module plus the game-side globals that gate it, set by [`super::game_sound`].
pub struct GameCd<D: CdDevice> {
    pub cd: Cd<D>,
    /// `cd_available`: a usable CD drive was found (1 = yes).
    pub cd_available: i32,
    /// `cd_music_on`: CD music is enabled in the options (1 = on).
    pub cd_music_on: i32,
    /// `cd_volume_level`: menu volume level 1 (`0xff`) / 2 (`0xa0`) / 3 (`0x50`).
    pub cd_volume_level: i32,
    /// `cd_volume`: the raw 0..=255 volume for `cd_set_game_volume`.
    pub cd_volume: i32,
}

impl<D: CdDevice> GameCd<D> {
    pub fn new(dev: D) -> Self {
        GameCd {
            cd: Cd::new(dev),
            cd_available: 0,
            cd_music_on: 0,
            cd_volume_level: 0,
            cd_volume: 0,
        }
    }

    /// Set the menu-level CD volume, then play audio `track`. Shared body of
    /// `cd_play_track2..6`; does nothing unless a drive is available and music is on.
    fn play_track_at_level(&mut self, track: i32) {
        if self.cd_available != 1 || self.cd_music_on != 1 {
            return;
        }
        if self.cd_volume_level == 1 {
            self.cd.cd_set_volume(0xff);
        }
        if self.cd_volume_level == 2 {
            self.cd.cd_set_volume(0xa0);
        }
        if self.cd_volume_level == 3 {
            self.cd.cd_set_volume(0x50);
        }
        self.cd.cd_play_track(track);
    }

    /// `cd_play_track2`.
    // mm2_fn 0x308b4
    // recreated: game0.c (f308b4)
    pub fn cd_play_track2(&mut self) {
        self.play_track_at_level(2);
    }

    /// `cd_play_track3`.
    // mm2_fn 0x30920
    // recreated: game2.c (f30920)
    pub fn cd_play_track3(&mut self) {
        self.play_track_at_level(3);
    }

    /// `cd_play_track4`.
    // mm2_fn 0x3098c
    // recreated: game2.c (f3098c)
    pub fn cd_play_track4(&mut self) {
        self.play_track_at_level(4);
    }

    /// `cd_play_track5`.
    // mm2_fn 0x309f8
    // recreated: game2.c (f309f8)
    pub fn cd_play_track5(&mut self) {
        self.play_track_at_level(5);
    }

    /// `cd_play_track6`.
    // mm2_fn 0x30a64
    // recreated: game2.c (f30a64)
    pub fn cd_play_track6(&mut self) {
        self.play_track_at_level(6);
    }

    /// `cd_set_game_volume` — apply the raw `cd_volume` (used while fading out at the end
    /// of a race).
    // mm2_fn 0x30ad0
    // recreated: game0.c (f30ad0)
    pub fn cd_set_game_volume(&mut self) {
        if self.cd_available != 1 || self.cd_music_on != 1 {
            return;
        }
        self.cd.cd_set_volume(self.cd_volume);
    }

    /// `cd_stop_music`.
    // mm2_fn 0x30b04
    // recreated: game2.c (f30b04)
    pub fn cd_stop_music(&mut self) {
        if self.cd_available == 1 && self.cd_music_on == 1 {
            self.cd.cd_stop();
        }
    }

    /// `cd_pause_music`.
    // mm2_fn 0x30b34
    // recreated: game2.c (f30b34)
    pub fn cd_pause_music(&mut self) {
        if self.cd_available == 1 && self.cd_music_on == 1 {
            self.cd.cd_pause();
        }
    }

    /// `cd_resume_music`.
    // mm2_fn 0x30b64
    // recreated: game2.c (f30b64)
    pub fn cd_resume_music(&mut self) {
        if self.cd_available == 1 && self.cd_music_on == 1 {
            self.cd.cd_resume();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- MSF / sector math ------------------------------------------------

    /// Inverse of `cd_split_msf`: pack m/s/f back into a 24-bit MSF word.
    fn pack_msf(m: u8, s: u8, f: u8) -> u32 {
        ((m as u32) << 16) | ((s as u32) << 8) | (f as u32)
    }

    #[test]
    fn split_msf_unpacks_each_byte() {
        assert_eq!(cd_split_msf(0x01_02_03), Msf { m: 1, s: 2, f: 3 });
        assert_eq!(cd_split_msf(0xff_ab_cd), Msf { m: 0xff, s: 0xab, f: 0xcd });
        // High bits above 24 are ignored.
        assert_eq!(cd_split_msf(0xaa_10_20_30), Msf { m: 0x10, s: 0x20, f: 0x30 });
    }

    #[test]
    fn split_msf_round_trips_through_pack() {
        for &(m, s, f) in &[(0u8, 0u8, 0u8), (0, 2, 0), (12, 34, 56), (73, 59, 74)] {
            let a = pack_msf(m, s, f);
            assert_eq!(cd_split_msf(a), Msf { m, s, f });
        }
    }

    #[test]
    fn msf_to_sector_pregap_is_150_frames() {
        // MSF 00:00:00 is 150 sectors before sector 0; the 2-second pregap (00:02:00)
        // is exactly sector 0.
        assert_eq!(cd_msf_to_sector(pack_msf(0, 0, 0)), -150);
        assert_eq!(cd_msf_to_sector(pack_msf(0, 2, 0)), 0);
        // One frame, one second, one minute past the pregap.
        assert_eq!(cd_msf_to_sector(pack_msf(0, 2, 1)), 1);
        assert_eq!(cd_msf_to_sector(pack_msf(0, 3, 0)), 75);
        assert_eq!(cd_msf_to_sector(pack_msf(1, 0, 0)), 4500 - 150);
        // A typical track start: 1 minute, 30 seconds, 0 frames.
        assert_eq!(cd_msf_to_sector(pack_msf(1, 30, 0)), 4500 + 30 * 75 - 150);
    }

    #[test]
    fn sector_msf_round_trip() {
        // sector -> MSF -> sector, going through the real split used by the module.
        fn sector_to_msf(sector: i32) -> u32 {
            let lba = sector + 150;
            let m = (lba / 4500) as u8;
            let s = ((lba % 4500) / 75) as u8;
            let f = (lba % 75) as u8;
            pack_msf(m, s, f)
        }
        for &sector in &[0, 1, 74, 75, 150, 4350, 100_000, 334_875] {
            assert_eq!(cd_msf_to_sector(sector_to_msf(sector)), sector);
        }
    }

    // ---- A spy CdDevice ---------------------------------------------------

    struct Spy {
        /// Recorded play requests: (start_sector, sectors).
        plays: Vec<(i32, i32)>,
        /// Number of stop requests.
        stops: u32,
        /// Volume control block written by the last IOCTL write (subfunction 3).
        last_volume_write: Option<[u8; 9]>,
        /// Disc TOC the spy reports: (first, last, leadout MSF).
        disc: (u8, u8, u32),
        /// Track start MSF the spy reports for a given track number.
        track_start: fn(i16) -> u32,
        /// Control byte reported for every track (0 = audio, 0x40 = data).
        track_ctrl: u8,
        /// Volume control block the spy returns on an IOCTL read (subfunction 4).
        volume_block: [u8; 9],
        /// Head position (sector) returned on a position read (subfunction 1).
        position: i32,
    }

    impl Default for Spy {
        fn default() -> Self {
            Spy {
                plays: Vec::new(),
                stops: 0,
                last_volume_write: None,
                disc: (0, 0, 0),
                track_start: zero_start,
                track_ctrl: 0,
                volume_block: [0; 9],
                position: 0,
            }
        }
    }

    impl CdDevice for Spy {
        fn send_request(&mut self, req: &[u8], data: &mut [u8]) -> u16 {
            match req[2] {
                CMD_PLAY_AUDIO => {
                    let start = get_i32(req, 14);
                    let count = get_i32(req, 18);
                    self.plays.push((start, count));
                    STAT_BUSY // report "busy" so cd_play_range terminates
                }
                CMD_STOP_AUDIO => {
                    self.stops += 1;
                    0 // not busy, so cd_stop_play terminates
                }
                CMD_IOCTL_WRITE => {
                    if data[0] == 3 {
                        let mut b = [0u8; 9];
                        b.copy_from_slice(data);
                        self.last_volume_write = Some(b);
                    }
                    0
                }
                CMD_IOCTL_READ => {
                    match data[0] {
                        1 => put_i32(data, 2, self.position), // head position
                        4 => data.copy_from_slice(&self.volume_block), // read volume
                        10 => {
                            // disc info: dbuf[1]=first, [2]=last, [3..7]=leadout MSF
                            data[1] = self.disc.0;
                            data[2] = self.disc.1;
                            put_i32(data, 3, self.disc.2 as i32);
                        }
                        0xb => {
                            // track info: start MSF at data[2..6], ctrl at data[6]
                            let track = data[1] as i16;
                            put_i32(data, 2, (self.track_start)(track) as i32);
                            data[6] = self.track_ctrl;
                        }
                        _ => {}
                    }
                    0
                }
                _ => 0,
            }
        }
    }

    fn zero_start(_t: i16) -> u32 {
        0
    }

    // ---- Request-packet bytes --------------------------------------------

    #[test]
    fn play_range_repeats_until_busy() {
        // A spy that only reports busy on its 3rd play, to prove the retry loop.
        struct Flaky {
            n: u32,
            plays: u32,
        }
        impl CdDevice for Flaky {
            fn send_request(&mut self, req: &[u8], _data: &mut [u8]) -> u16 {
                if req[2] == CMD_PLAY_AUDIO {
                    self.plays += 1;
                    self.n += 1;
                    if self.n >= 3 {
                        return STAT_BUSY;
                    }
                }
                0
            }
        }
        let mut cd = Cd::new(Flaky { n: 0, plays: 0 });
        cd.cd_play_range(500, 900);
        assert_eq!(cd.device().plays, 3);
        assert_eq!(get_i32(&cd.rplay, 14), 500);
        assert_eq!(get_i32(&cd.rplay, 18), 400);
    }

    // ---- Volume conversion ------------------------------------------------

    #[test]
    fn set_volume_writes_both_channels_and_clamps() {
        // A control block with sentinels in the other fields to prove they survive.
        let spy = Spy {
            volume_block: [4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
            ..Spy::default()
        };
        let mut cd = Cd::new(spy);

        cd.cd_set_volume(0xa0);
        let w = cd.device().last_volume_write.unwrap();
        assert_eq!(w[0], 3, "write subfunction");
        assert_eq!(w[2], 0xa0, "channel 0 volume");
        assert_eq!(w[4], 0xa0, "channel 1 volume");
        // Untouched fields preserved from the read block.
        assert_eq!(w[1], 0x11);
        assert_eq!(w[3], 0x33);
        assert_eq!(w[5], 0x55);

        // Clamping of out-of-range values.
        cd.cd_set_volume(-5);
        assert_eq!(cd.device().last_volume_write.unwrap()[2], 0);
        cd.cd_set_volume(999);
        assert_eq!(cd.device().last_volume_write.unwrap()[2], 255);
    }

    // ---- cd_play_trackN mappings -----------------------------------------

    fn disc_spy() -> Spy {
        Spy {
            // Audio tracks 1..=6; each track N starts at MSF for sector N*1000 is awkward,
            // so report a fixed MSF per track via track_start below.
            disc: (1, 6, pack_msf(60, 0, 0)), // leadout
            track_start: |t| pack_msf(t as u8, 0, 0), // track N -> MSF 0xN:00:00
            track_ctrl: 0, // audio
            ..Spy::default()
        }
    }

    #[test]
    fn play_track2_plays_track_2_at_level_1_volume() {
        let mut g = GameCd::new(disc_spy());
        g.cd_available = 1;
        g.cd_music_on = 1;
        g.cd_volume_level = 1; // -> 0xff

        g.cd_play_track2();

        // Volume 0xff was written.
        assert_eq!(g.cd.device().last_volume_write.unwrap()[2], 0xff);
        // Playback started at track 2's start and ran to track 3's start.
        let start2 = cd_msf_to_sector(pack_msf(2, 0, 0));
        let start3 = cd_msf_to_sector(pack_msf(3, 0, 0));
        let last_play = *g.cd.device().plays.last().unwrap();
        assert_eq!(last_play, (start2, start3 - start2));
        assert!(g.cd.playing);
    }

    #[test]
    fn play_track6_runs_to_leadout_at_level_3_volume() {
        let mut g = GameCd::new(disc_spy());
        g.cd_available = 1;
        g.cd_music_on = 1;
        g.cd_volume_level = 3; // -> 0x50

        g.cd_play_track6();

        assert_eq!(g.cd.device().last_volume_write.unwrap()[2], 0x50);
        // Last track: end is the lead-out.
        let start6 = cd_msf_to_sector(pack_msf(6, 0, 0));
        let leadout = cd_msf_to_sector(pack_msf(60, 0, 0));
        let last_play = *g.cd.device().plays.last().unwrap();
        assert_eq!(last_play, (start6, leadout - start6));
    }

    #[test]
    fn play_track_does_nothing_when_unavailable() {
        let mut g = GameCd::new(disc_spy());
        g.cd_available = 0; // no drive
        g.cd_music_on = 1;
        g.cd_play_track3();
        assert!(g.cd.device().plays.is_empty());
        assert!(!g.cd.playing);
    }

    #[test]
    fn data_track_is_rejected() {
        let mut spy = disc_spy();
        spy.track_ctrl = 0x40; // data track
        let mut cd = Cd::new(spy);
        assert!(!cd.cd_play_track(2));
        assert!(!cd.playing);
    }

    #[test]
    fn out_of_range_track_is_rejected() {
        let mut cd = Cd::new(disc_spy()); // first=1, last=6
        assert!(!cd.cd_play_track(7));
        assert!(!cd.cd_play_track(0));
    }

    #[test]
    fn disc_info_retry_clamps_many_tracks() {
        let mut spy = disc_spy();
        spy.disc = (1, 40, pack_msf(60, 0, 0));
        let mut cd = Cd::new(spy);
        assert!(cd.cd_read_disc_info_retry());
        assert_eq!(cd.last, 35); // >30 clamped to 35
    }

    // ---- pause / resume bookkeeping --------------------------------------

    #[test]
    fn pause_stores_position_and_resume_plays_to_end() {
        let mut spy = disc_spy();
        spy.position = 1234;
        let mut g = GameCd::new(spy);
        g.cd_available = 1;
        g.cd_music_on = 1;
        g.cd_volume_level = 2;
        g.cd_play_track3();
        assert!(g.cd.playing && !g.cd.paused);
        let play_end = g.cd.play_end;

        g.cd_pause_music();
        assert!(g.cd.paused);
        assert_eq!(g.cd.pause_pos, 1234);

        let plays_before = g.cd.device().plays.len();
        g.cd_resume_music();
        assert!(!g.cd.paused);
        // Resume plays from the stored position to the track end.
        let last_play = *g.cd.device().plays.last().unwrap();
        assert_eq!(last_play, (1234, play_end - 1234));
        assert!(g.cd.device().plays.len() > plays_before);
    }

    #[test]
    fn stop_music_clears_state() {
        let mut g = GameCd::new(disc_spy());
        g.cd_available = 1;
        g.cd_music_on = 1;
        g.cd_volume_level = 1;
        g.cd_play_track4();
        assert!(g.cd.playing);
        g.cd_stop_music();
        assert!(!g.cd.playing);
        assert!(!g.cd.paused);
    }
}
