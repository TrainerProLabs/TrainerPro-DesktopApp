//! Synthetic FIT messages independent of the writer's profile constants.
use tp_core::fit::{checksum, equivalent_recording, FitDecodeError};

const ENUM: u8 = 0;
const U8: u8 = 2;
const U16: u8 = 0x84;
const U32: u8 = 0x86;
const I32: u8 = 0x85;
const TEXT: u8 = 7;
const FTP: u16 = 200;

fn message(number: u8, fields: &[(u8, u8, &[u8])]) -> Vec<u8> {
    let mut data = vec![0x40, 0, 0, number, 0, fields.len() as u8];
    for (id, base, bytes) in fields {
        data.extend([*id, bytes.len() as u8, *base]);
    }
    data.push(0);
    for (_, _, bytes) in fields {
        data.extend(*bytes);
    }
    data
}

fn file(messages: &[Vec<u8>], profile: u16) -> Vec<u8> {
    let mut fit = vec![12, 0x20];
    fit.extend(profile.to_le_bytes());
    let body = messages.concat();
    fit.extend((body.len() as u32).to_le_bytes());
    fit.extend(b".FIT");
    fit.extend(body);
    fit.extend(checksum(&fit).to_le_bytes());
    fit
}

fn creator(name: &[u8]) -> Vec<u8> {
    message(23, &[(0, U8, &[0]), (27, TEXT, name)])
}

fn session(extra: &[(u8, u8, &[u8])]) -> Vec<u8> {
    let mut fields: Vec<(u8, u8, &[u8])> = vec![
        (2, U32, &[0, 0, 0, 0]),
        (5, ENUM, &[2]),
        (7, U32, &[0x10, 0x27, 0, 0]), // elapsed 10s
    ];
    fields.extend_from_slice(extra);
    message(18, &fields)
}

fn timer(event_type: u8) -> Vec<u8> {
    message(
        21,
        &[
            (253, U32, &0u32.to_le_bytes()),
            (0, ENUM, &[0]),
            (1, ENUM, &[event_type]),
        ],
    )
}

fn record(seconds: u32, latitude: i32, power: u16) -> Vec<u8> {
    message(
        20,
        &[
            (253, U32, &seconds.to_le_bytes()),
            (0, I32, &latitude.to_le_bytes()),
            (7, U16, &power.to_le_bytes()),
        ],
    )
}

fn activity() -> Vec<Vec<u8>> {
    vec![
        message(
            0,
            &[(0, ENUM, &[4]), (1, U16, &[255, 0]), (2, U16, &[1, 0])],
        ),
        creator(b"TrainerPro\0"),
        message(7, &[(3, U16, &FTP.to_le_bytes())]),
        timer(0),
        record(1, 3, 0),
        message(19, &[(71, U16, &[0, 0])]),
        session(&[]),
    ]
}

fn step(duration_ms: u32) -> Vec<u8> {
    message(
        27,
        &[
            (254, U16, &[0, 0]),
            (1, ENUM, &[0]),
            (2, U32, &duration_ms.to_le_bytes()),
            (3, ENUM, &[2]), // open
        ],
    )
}

#[test]
fn a_stripped_export_keeps_the_richer_recording_in_one_direction_only() {
    let incoming = file(&activity(), 21_217);
    let mut saved = activity();
    saved[1] = creator(b"TrainerPro\0\0\0\0\0");
    saved[6] = session(&[(101, U16, &FTP.to_le_bytes())]);
    saved.insert(3, message(26, &[(6, U16, &[1, 0])]));
    saved.insert(4, step(10_000));
    let original = file(&saved, 21_158);
    assert!(equivalent_recording(&original, &incoming).unwrap());
    assert!(!equivalent_recording(&incoming, &original).unwrap());

    saved[4] = step(9_000);
    assert!(!equivalent_recording(&original, &file(&saved, 21_217)).unwrap());
    saved.remove(4);
    let partial = file(&saved, 21_217);
    assert!(!equivalent_recording(&original, &partial).unwrap());
    assert!(!equivalent_recording(&partial, &incoming).unwrap());
    assert!(!equivalent_recording(&partial, &file(&saved, 21_158)).unwrap());
}

#[test]
fn ftp_exception_requires_the_exact_trainerpro_duplicate() {
    let mut saved = activity();
    let export = file(&saved, 21_217);
    for mismatch in [
        session(&[(101, U8, &[FTP as u8])]), // actual torque effectiveness
        session(&[(101, U16, &(FTP + 1).to_le_bytes())]),
        session(&[(45, U16, &FTP.to_le_bytes())]),
    ] {
        saved[6] = mismatch;
        assert!(!equivalent_recording(&file(&saved, 21_158), &export).unwrap());
    }
    saved = activity();
    saved[1] = creator(b"Other recorder");
    let export = file(&saved, 21_217);
    saved[6] = session(&[(101, U16, &FTP.to_le_bytes())]);
    assert!(!equivalent_recording(&file(&saved, 21_158), &export).unwrap());
}

#[test]
fn changes_outside_the_activity_projection_and_unknown_vs_zero_conflict() {
    let original = file(&activity(), 21_158);
    for (position, changed) in [
        (1, creator(b"Another device")),
        (3, timer(1)),
        (4, record(1, 4, 0)),
        (4, record(2, 3, 0)),
        (4, record(1, 3, u16::MAX)),
        (5, message(19, &[(71, U16, &[1, 0])])),
        (6, session(&[(99, U8, &[0])])),
    ] {
        let mut changed_activity = activity();
        changed_activity[position] = changed;
        assert!(!equivalent_recording(&original, &file(&changed_activity, 21_217)).unwrap());
    }
    let mut reordered = activity();
    reordered.swap(1, 2);
    assert!(!equivalent_recording(&original, &file(&reordered, 21_217)).unwrap());
}

#[test]
fn compare_expanded_timestamps_endianness_and_missing_values() {
    let original = file(&activity(), 21_158);
    let mut compressed = activity();
    // Big-endian record definition, reordered fields, compressed timestamp
    // one second after timer start. Invalid HR equals an omitted HR field.
    compressed[4] = vec![
        0x40, 0, 1, 0, 20, 3, 7, 2, U16, 0, 4, I32, 3, 1, U8, 0x81, 0, 0, 0, 0, 0, 3, 255,
    ];
    assert!(equivalent_recording(&original, &file(&compressed, 21_217)).unwrap());
}

#[test]
fn damaged_or_ambiguous_input_never_establishes_equivalence() {
    let original = file(&activity(), 21_158);
    let mut corrupt = original.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(matches!(
        equivalent_recording(&original, &corrupt),
        Err(FitDecodeError::InvalidEncoding)
    ));
    let mut duplicate_field = activity();
    duplicate_field[5] = message(19, &[(71, U16, &[1, 0]), (71, U16, &[0, 0])]);
    assert!(matches!(
        equivalent_recording(&original, &file(&duplicate_field, 21_217)),
        Err(FitDecodeError::InvalidEncoding)
    ));
    let mut unknown = activity();
    unknown[5] = message(19, &[(71, 0x91, &[0, 0])]);
    assert!(matches!(
        equivalent_recording(&original, &file(&unknown, 21_217)),
        Err(FitDecodeError::InvalidEncoding)
    ));
    let mut developer = activity();
    developer.push(vec![0x60, 0, 0, 20, 0, 0, 1, 0, 1, 0]);
    assert!(matches!(
        equivalent_recording(&original, &file(&developer, 21_217)),
        Err(FitDecodeError::UnsupportedActivity)
    ));
}

#[test]
fn compressed_timestamp_cannot_mask_a_different_explicit_timestamp() {
    const RECORD_DATA_HEADER: usize = 15;
    const COMPRESSED_SECOND_ONE: u8 = 0x81;
    let original = file(&activity(), 21_158);
    let mut ambiguous = activity();
    ambiguous[4] = record(0, 3, 0);
    ambiguous[4][RECORD_DATA_HEADER] = COMPRESSED_SECOND_ONE;
    let export = file(&ambiguous, 21_217);
    // The activity view historically expands this to second one.
    assert_eq!(
        tp_core::fit::decode_activity(&export).unwrap().records[0].elapsed_seconds,
        1.0
    );
    for (a, b) in [(&original, &export), (&export, &original)] {
        assert!(matches!(
            equivalent_recording(a, b),
            Err(FitDecodeError::InvalidCompressedTimestamp)
        ));
    }
}
