#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::mobility::MobilityWorld;
use simumonde_agents::mobility::infrastructure_codec::{
    InfrastructureBounds, InfrastructureCheckpoint, InfrastructureCodecError, decode, encode,
};
use simumonde_agents::occupancy::{AdmissionCheckpoint, Rectangle};
use simumonde_agents::road::{ROAD_CLOSURE_VERSION, RoadClosureCheckpoint, RoadError, RoadNetwork};

const BOUNDS: InfrastructureBounds = InfrastructureBounds {
    places: 1,
    population: 2,
    now: 28_801.0,
};

fn checkpoint() -> InfrastructureCheckpoint {
    (
        RoadClosureCheckpoint {
            version: ROAD_CLOSURE_VERSION,
            closed_edges: vec![(1, 2)],
        },
        AdmissionCheckpoint {
            capacity_overrides: vec![(0, 2)],
            queues: vec![(
                0,
                vec![Request {
                    id: 1,
                    first: 28_799.5,
                    last: 28_800.0,
                }],
            )],
        },
    )
}

#[test]
fn exact_format_round_trips_and_rejects_truncation_or_malformed_ids_times_and_lengths() {
    let source = checkpoint();
    let encoded = encode(&source, BOUNDS).unwrap();
    assert_eq!(encoded.len(), 57);
    assert_eq!(
        &encoded[..21],
        b"SMINFRA1\x01\x00\x01\x01\x00\x00\x00\x01\x00\x00\x00\x01\x02"
    );
    assert_eq!(decode(&encoded, BOUNDS), Ok(source));
    for offset in 0..encoded.len() {
        assert!(decode(&encoded[..offset], BOUNDS).is_err());
    }
    let mut invalid = encoded.clone();
    invalid.push(0);
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Format)
    );
    let mut invalid = encoded.clone();
    invalid[33..37].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Admission)
    );
    let mut invalid = encoded.clone();
    invalid[37..41].copy_from_slice(&2_u32.to_le_bytes());
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Admission)
    );
    let mut invalid = encoded.clone();
    invalid[41..49].copy_from_slice(&f64::NAN.to_le_bytes());
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Admission)
    );
    let mut invalid = encoded.clone();
    invalid[49..57].copy_from_slice(&28_802.0_f64.to_le_bytes());
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Admission)
    );
    let mut invalid = encoded.clone();
    invalid[19] = 255;
    assert_eq!(
        decode(&invalid, BOUNDS),
        Err(InfrastructureCodecError::Road(RoadError::Edge))
    );
}

#[test]
fn typed_validation_rejects_duplicate_roads_queues_and_requests() {
    let mut duplicate_roads = checkpoint();
    duplicate_roads.0.closed_edges.push((2, 1));
    assert_eq!(
        encode(&duplicate_roads, BOUNDS),
        Err(InfrastructureCodecError::Road(RoadError::DuplicateEdge))
    );
    let mut duplicate_queues = checkpoint();
    duplicate_queues
        .1
        .queues
        .push(duplicate_queues.1.queues[0].clone());
    assert_eq!(
        encode(
            &duplicate_queues,
            InfrastructureBounds {
                places: 2,
                ..BOUNDS
            }
        ),
        Err(InfrastructureCodecError::Admission)
    );
    let mut duplicate_requests = checkpoint();
    let request = duplicate_requests.1.queues[0].1[0];
    duplicate_requests.1.queues[0].1.push(request);
    assert_eq!(
        encode(&duplicate_requests, BOUNDS),
        Err(InfrastructureCodecError::Admission)
    );
    assert!(matches!(
        decode(&vec![0; 16 * 1024 * 1024 + 1], BOUNDS),
        Err(InfrastructureCodecError::TooLarge)
    ));
}

#[test]
fn decoded_checkpoint_restores_live_infrastructure_and_the_trip_advances() {
    let place = Rectangle {
        x: 1500.0,
        y: 1450.0,
        width: 10.0,
        height: 10.0,
    };
    let mut road = RoadNetwork::default();
    road.set_closed(1, 2, true).unwrap();
    let mut world = MobilityWorld::new(2, 1, road, &[(place, 5)]).unwrap();
    let x = world.mobility().population().x()[0];
    let y = world.mobility().population().y()[0];
    world.set_goal(0, [x + 25.0, y]).unwrap();
    world.set_observer([f64::from(x), f64::from(y)]).unwrap();
    world.set_building_limit(0, 0).unwrap();
    let prior = world.infrastructure_checkpoint();
    let clock = (world.time(), world.tick());

    let mut source = checkpoint();
    source.0.closed_edges.clear();
    let bytes = encode(&source, BOUNDS).unwrap();
    let mut malformed = bytes.clone();
    malformed.pop();
    assert!(decode(&malformed, BOUNDS).is_err());
    assert_eq!(world.infrastructure_checkpoint(), prior);
    assert_eq!((world.time(), world.tick()), clock);
    let restored = decode(&bytes, BOUNDS).unwrap();
    assert!(
        world
            .restore_infrastructure_checkpoint(&restored)
            .unwrap()
            .changed
    );
    assert_eq!(world.infrastructure_checkpoint(), source);
    assert_eq!((world.time(), world.tick()), clock);
    assert_eq!(world.mobility().population().x()[0], x);
    world.step(0.5, 1.0).unwrap();
    assert!(world.mobility().population().x()[0] > x);
}
