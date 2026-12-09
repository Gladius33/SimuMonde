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

#[test]
fn offline_position_sample_uses_exact_frames_and_leaves_files_untouched() {
    use simumonde_core::render_frame::{ClockedObservation, ObservationFrame, ObservedAgent};
    let root = std::env::temp_dir().join(format!("simumonde-sample-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let older = root.join("first.smcfrm");
    let newer = root.join("second.smcfrm");
    let write = |path: &std::path::Path, revision, time_seconds, x, y| {
        let frame = ClockedObservation {
            phase_id: 7,
            revision,
            frame: ObservationFrame {
                tick: revision,
                time_seconds,
                agents: vec![ObservedAgent {
                    id: 1,
                    x,
                    y,
                    moving: false,
                    at_goal: false,
                }],
            },
        };
        let mut bytes = Vec::new();
        frame.write_to(&mut bytes).unwrap();
        std::fs::write(path, &bytes).unwrap();
        bytes
    };
    let a = write(&older, 1, 0.0, 0.0, 0.0);
    let b = write(&newer, 3, 10.0, 10.0, 20.0);
    let ask = |phase: &str, id: &str, time: &str| {
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg("sample-position")
            .arg(&older)
            .arg(&newer)
            .args([phase, id, time])
            .output()
            .unwrap()
    };
    let result = ask("7", "1", "5");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .ends_with("7\t1\t3\t1\t5\t5\t10\tinterpolated\n")
    );
    for result in [ask("6", "1", "5"), ask("7", "2", "5"), ask("7", "1", "NaN")] {
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
    assert_eq!(std::fs::read(&older).unwrap(), a);
    assert_eq!(std::fs::read(&newer).unwrap(), b);
    let mut padded = b;
    padded.push(0);
    std::fs::write(&newer, &padded).unwrap();
    let trailing = ask("7", "1", "5");
    assert!(!trailing.status.success());
    assert!(trailing.stdout.is_empty());
    assert_eq!(std::fs::read(&newer).unwrap(), padded);
    std::fs::remove_dir_all(&root).unwrap();
}
