use super::records::{pack, unpack};
use super::*;

#[test]
fn a_record_keeps_time_name_and_driver() {
    let text = unpack(&pack(&[1, 2, 3, 4, 6, 13], b"SPIDER"));
    assert_eq!(text[..5], [1, 2, 3, 4, 6], "the last digit is always even");
    assert_eq!(&text[5..11], b"SPIDER");
    assert_eq!(text[11], 13);
}

#[test]
fn without_files_the_front_end_waits_and_does_not_stop() {
    let mut front = Runner::new(Options { sound: true, clock: [0; 3], skip_videos: false });
    let mut frames = 0;
    for _ in 0..3000 {
        match front.resume().expect("nobody chose QUIT") {
            Request::Frame => frames += 1,
            Request::Read(_) | Request::Load(_) => front.answer(None),
            Request::Save(..) => {}
            other => panic!("{other:?}"),
        }
    }
    assert!(frames > 2000);
}
