#![cfg(feature = "navigation")]

use std::process::Command;

#[test]
fn a_separate_decoder_reads_stable_ids_and_real_world_motion() {
    let child = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .args(["frames", "24"])
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(child.stderr.is_empty());

    // Deliberately decode the documented bytes without linking the frame
    // model or using its decoder: this is a standalone client's view.
    let (frames, remainder) = child.stdout.as_chunks::<{ 28 + 4 * 13 }>();
    let mut frames = frames.iter();
    let mut initial_x = 0.0;
    for tick in 0..=24 {
        let bytes = frames.next().unwrap();
        assert_eq!(&bytes[..8], b"SMRFRM01");
        assert_eq!(u64::from_le_bytes(bytes[8..16].try_into().unwrap()), tick);
        assert_eq!(
            f64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            28_800.0 + tick as f64 * 1.5
        );
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 4);
        for (index, row) in bytes[28..].as_chunks::<13>().0.iter().enumerate() {
            assert_eq!(
                u32::from_le_bytes(row[..4].try_into().unwrap()),
                index as u32 + 1
            );
            let x = f32::from_le_bytes(row[4..8].try_into().unwrap());
            let y = f32::from_le_bytes(row[8..12].try_into().unwrap());
            assert!(x.is_finite() && y.is_finite());
            assert_eq!(row[12] & !3, 0);
            if index == 0 {
                match tick {
                    0 => initial_x = x,
                    8 => {
                        assert!(x > initial_x);
                        assert_eq!(row[12], 1);
                    }
                    24 => {
                        assert!((x - initial_x - 30.0).abs() < 0.001);
                        assert_eq!(row[12], 2);
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(frames.next().is_none());
    assert!(remainder.is_empty());
}
