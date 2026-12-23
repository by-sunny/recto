#![cfg(windows)]

const PLACE_OF_THE_HEADER: usize = 0x3C;
const SUBSYSTEM_WITHIN_THE_HEADER: usize = 4 + 20 + 68;
const WINDOWS_WITHOUT_A_CONSOLE: [u8; 2] = [2, 0];

#[test]
fn no_console_window_opens_beside_the_program() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_recto")).expect("the program");
    let place = &program[PLACE_OF_THE_HEADER..][..4];
    let header = u32::from_le_bytes(place.try_into().expect("four bytes")) as usize;
    assert_eq!(&program[header..][..4], b"PE\0\0");
    let subsystem = &program[header + SUBSYSTEM_WITHIN_THE_HEADER..][..2];
    assert_eq!(subsystem, WINDOWS_WITHOUT_A_CONSOLE);
}
