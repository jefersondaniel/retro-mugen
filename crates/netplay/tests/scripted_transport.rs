//! The scripted transport: its lobby, its two lanes, and that a seed decides everything it does.

mod support;

use netplay::{
    DatagramBytes, ScriptedTransport, StepRange, TransportDesk, TransportEvent, TransportFailure, TransportRequest,
    TransportScript,
};
use netplay_protocol::{GameDataDigest, LobbyReply, Refusal, RoomCode, Seat};

use support::peers::{connect, the_test_key};

/// Everything the network can do wrong, and a lot of it.
const AWFUL_NETWORK: TransportScript = TransportScript {
    loss_percent: 50,
    duplicate_percent: 30,
    datagram_delay: StepRange {
        shortest: 0,
        longest: 9,
    },
    reorder: true,
    message_delay: 4,
};

fn all_events(desk: &mut TransportDesk) -> Vec<TransportEvent> {
    std::iter::from_fn(|| desk.next_event()).collect()
}

fn seat_of(event: &TransportEvent) -> &Seat {
    match event {
        TransportEvent::Lobby(LobbyReply::Seated(seat)) => seat,
        other => panic!("{other:?} is no seat"),
    }
}

#[test]
fn a_room_seats_its_maker_first_and_connects_both() {
    let (mut first, mut second) = (TransportDesk::new(), TransportDesk::new());
    let mut transport = ScriptedTransport::new(1, TransportScript::PERFECT);
    first
        .request(TransportRequest::CreateRoom { key: the_test_key() })
        .unwrap();
    transport.step(&mut first, &mut second);
    let made = all_events(&mut first);
    let code = seat_of(&made[0]).code;
    assert_eq!(seat_of(&made[0]).seat, 0);
    assert!(!seat_of(&made[0]).quick_match);

    let wrong_code = RoomCode::from_number((code.number() + 1) % RoomCode::COUNT).unwrap();
    second
        .request(TransportRequest::JoinRoom {
            code: wrong_code,
            key: the_test_key(),
        })
        .unwrap();
    let mut other_data = the_test_key();
    other_data.game_data_digest = GameDataDigest::from_bytes([0; 32]);
    second
        .request(TransportRequest::JoinRoom { code, key: other_data })
        .unwrap();
    second
        .request(TransportRequest::JoinRoom {
            code,
            key: the_test_key(),
        })
        .unwrap();
    transport.step(&mut first, &mut second);
    let joined = all_events(&mut second);
    assert_eq!(
        joined[0],
        TransportEvent::Lobby(LobbyReply::Refused(Refusal::RoomNotFound))
    );
    assert_eq!(
        joined[1],
        TransportEvent::Lobby(LobbyReply::Refused(Refusal::GameDataDiffers))
    );
    assert_eq!(seat_of(&joined[2]).seat, 1);
    assert_eq!(seat_of(&joined[2]).code, code);
    assert_eq!(joined[3], TransportEvent::PeerConnected);
    assert_eq!(all_events(&mut first), [TransportEvent::PeerConnected]);
    assert!(transport.is_connected());
}

#[test]
fn the_queue_seats_who_waited_longer_first() {
    let (mut first, mut second) = (TransportDesk::new(), TransportDesk::new());
    let mut transport = ScriptedTransport::new(2, TransportScript::PERFECT);
    second
        .request(TransportRequest::JoinQueue { key: the_test_key() })
        .unwrap();
    transport.step(&mut first, &mut second);
    assert_eq!(all_events(&mut second), [TransportEvent::Lobby(LobbyReply::Queued)]);
    first
        .request(TransportRequest::JoinQueue { key: the_test_key() })
        .unwrap();
    transport.step(&mut first, &mut second);
    let waited = all_events(&mut second);
    let came = all_events(&mut first);
    assert_eq!((seat_of(&waited[0]).seat, seat_of(&came[0]).seat), (0, 1));
    assert_eq!(seat_of(&waited[0]).code, seat_of(&came[0]).code);
    assert!(seat_of(&waited[0]).quick_match && seat_of(&came[0]).quick_match);
    assert_eq!(waited[1], TransportEvent::PeerConnected);
    assert_eq!(came[1], TransportEvent::PeerConnected);
}

#[test]
fn messages_arrive_all_and_in_order_on_an_awful_network() {
    let (mut first, mut second) = (TransportDesk::new(), TransportDesk::new());
    let mut transport = ScriptedTransport::new(3, AWFUL_NETWORK);
    connect(&mut transport, &mut first, &mut second);
    let mut received = Vec::new();
    for message in 0..200_u8 {
        first.request(TransportRequest::Message(vec![message])).unwrap();
        first.send_datagram(&DatagramBytes::from_slice(&[message]).unwrap());
        transport.step(&mut first, &mut second);
        received.extend(all_events(&mut second));
    }
    for _ in 0..20 {
        transport.step(&mut first, &mut second);
        received.extend(all_events(&mut second));
    }
    let messages: Vec<u8> = received
        .iter()
        .filter_map(|event| match event {
            TransportEvent::Message(bytes) => Some(bytes[0]),
            _ => None,
        })
        .collect();
    assert_eq!(messages, (0..200).collect::<Vec<u8>>());
    let datagrams: Vec<u8> = received
        .iter()
        .filter_map(|event| match event {
            TransportEvent::Datagram(bytes) => Some(bytes.as_slice()[0]),
            _ => None,
        })
        .collect();
    assert!(datagrams.len() < 200, "some are lost");
    assert!(datagrams.windows(2).any(|pair| pair[0] == pair[1]), "some repeat");
    assert!(
        datagrams.windows(2).any(|pair| pair[0] > pair[1]),
        "some overtake others"
    );
}

#[test]
fn a_seed_decides_everything() {
    let run = |seed| {
        let (mut first, mut second) = (TransportDesk::new(), TransportDesk::new());
        let mut transport = ScriptedTransport::new(seed, AWFUL_NETWORK);
        connect(&mut transport, &mut first, &mut second);
        let mut received = Vec::new();
        for message in 0..100_u8 {
            first.send_datagram(&DatagramBytes::from_slice(&[message]).unwrap());
            transport.step(&mut first, &mut second);
            received.push(all_events(&mut second));
        }
        received
    };
    assert_eq!(run(4), run(4));
    assert_ne!(run(4), run(5));
}

#[test]
fn leaving_tells_the_peer_and_messages_then_fail() {
    let (mut first, mut second) = (TransportDesk::new(), TransportDesk::new());
    let mut transport = ScriptedTransport::new(6, TransportScript::PERFECT);
    connect(&mut transport, &mut first, &mut second);
    second.request(TransportRequest::Leave).unwrap();
    transport.step(&mut first, &mut second);
    assert_eq!(all_events(&mut first), [TransportEvent::PeerLeft]);
    first.request(TransportRequest::Message(vec![1])).unwrap();
    transport.step(&mut first, &mut second);
    assert_eq!(
        all_events(&mut first),
        [TransportEvent::Failed(TransportFailure::NoPeer)]
    );
    assert!(all_events(&mut second).is_empty());
}
