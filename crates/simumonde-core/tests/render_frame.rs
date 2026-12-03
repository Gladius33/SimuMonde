use simumonde_core::render_frame::{FrameError, ObservationFrame, ObservedAgent};

fn frame() -> ObservationFrame {
    ObservationFrame {
        tick: 2,
        time_seconds: 30.0,
        agents: vec![ObservedAgent {
            id: 1,
            x: 1.0,
            y: 2.0,
            moving: true,
            at_goal: false,
        }],
    }
}

#[test]
fn roundtrip_multiple_versioned_frames_then_clean_eof() {
    let a = frame();
    let b = ObservationFrame {
        tick: 3,
        ..a.clone()
    };
    let mut bytes = Vec::new();
    a.write_to(&mut bytes).unwrap();
    b.write_to(&mut bytes).unwrap();
    let mut reader = bytes.as_slice();
    assert_eq!(ObservationFrame::read_from(&mut reader).unwrap(), Some(a));
    assert_eq!(ObservationFrame::read_from(&mut reader).unwrap(), Some(b));
    assert_eq!(ObservationFrame::read_from(&mut reader).unwrap(), None);
}

#[test]
fn invalid_frames_fail_on_read_and_before_any_write() {
    let mut invalid = frame();
    invalid.agents.push(invalid.agents[0]);
    let mut bytes = Vec::new();
    assert!(matches!(
        invalid.write_to(&mut bytes),
        Err(FrameError::InvalidFrame)
    ));
    assert!(bytes.is_empty());
    frame().write_to(&mut bytes).unwrap();
    assert!(matches!(
        ObservationFrame::read_from(&bytes[..bytes.len() - 1]),
        Err(FrameError::Io(_))
    ));
    let mut oversized = bytes.clone();
    oversized[24..28].copy_from_slice(&100_001_u32.to_le_bytes());
    assert!(matches!(
        ObservationFrame::read_from(oversized.as_slice()),
        Err(FrameError::TooManyAgents)
    ));
    *bytes.last_mut().unwrap() = 0x80;
    assert!(matches!(
        ObservationFrame::read_from(bytes.as_slice()),
        Err(FrameError::InvalidFrame)
    ));
}
