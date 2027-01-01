use super::*;

fn waiting(count: usize) -> Session {
    let mut session = Session::new(&VideoLimits::default());
    session.pending.extend((0..count).map(|_| Packet {
        stream: 0,
        pts: None,
        dts: None,
        duration: 0,
        keyframe: false,
        data: vec![0; 3],
    }));
    session.account(0);
    session
}

#[test]
fn waiting_packets_are_charged_whole() {
    let one = std::mem::size_of::<Packet>() + 3;
    assert_eq!(waiting(10).buffered(), 10 * one);
    assert_eq!(waiting(80).buffered(), 80 * one);
}

#[test]
fn waiting_packets_past_the_limit_are_refused() {
    let mut session = waiting(80);
    session.limits.max_packet_bytes = session.buffered();
    assert!(session.check_memory().is_ok());
    session.limits.max_packet_bytes -= 1;
    assert!(matches!(
        session.check_memory(),
        Err(CodecError::Limit(StructureLimit::PacketBytes(_)))
    ));
}

#[test]
fn a_packet_that_leaves_is_no_longer_charged() {
    let mut session = waiting(2);
    session.add(EsKind::AacAdts, None).unwrap();
    let held = session.buffered();
    assert!(session.pop().is_some());
    assert!(session.buffered() < held);
    assert!(session.pop().is_some());
    assert_eq!(session.pending_bytes, 0);
}

#[test]
fn a_long_packet_is_refused_before_all_of_it_is_split() {
    let mut session = Session::new(&VideoLimits::default());
    let stream = session.add(EsKind::AacAdts, None).unwrap();
    session.limits.max_packet_bytes = 1000;
    let frame = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x1F, 0xFC, 0];
    let frames = 4 * PIECE_BYTES / frame.len();
    let pes = Pes {
        pts: Some(0),
        dts: None,
        data: frame.repeat(frames),
        random_access: true,
    };
    assert!(matches!(
        session.feed(stream, &pes),
        Err(CodecError::Limit(StructureLimit::PacketBytes(_)))
    ));
    assert!(!session.pending.is_empty() && session.pending.len() <= frames / 4);
}
