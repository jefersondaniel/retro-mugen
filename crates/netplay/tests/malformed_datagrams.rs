//! What arrives from the network is untrusted: no datagram, however made, panics a session.

mod support;

use mugen_random::Random;
use netplay::{
    DatagramBytes, DatagramReceipt, ScriptedTransport, SeatSet, SessionEvent, SessionSettings, TransportScript,
    DATAGRAM_CAPACITY,
};

use support::peers::{changing_buttons, connect, step, Peer, MILLISECONDS_PER_STEP};

/// A real datagram from the other peer, after it has run a while.
fn real_datagram(other: &mut Peer) -> DatagramBytes {
    for step in 0..40 {
        other.advance(step * MILLISECONDS_PER_STEP);
    }
    other.outgoing
}

fn peers() -> (Peer, Peer) {
    let settings = SessionSettings::default();
    let receiver = Peer::new(settings, SeatSet::one(0), SeatSet::one(1), changing_buttons);
    let sender = Peer::new(settings, SeatSet::one(1), SeatSet::one(0), changing_buttons);
    (receiver, sender)
}

#[test]
fn cut_short_or_from_other_seats_is_dropped() {
    let (mut receiver, mut sender) = peers();
    let datagram = real_datagram(&mut sender);
    let bytes = datagram.as_slice();
    for length in 0..bytes.len() {
        assert_eq!(
            receiver.session.receive(&bytes[..length], 0),
            DatagramReceipt::Dropped,
            "{length}"
        );
    }
    // The sender holds seat 1, which this peer holds too.
    let mut same_seat = Peer::new(
        SessionSettings::default(),
        SeatSet::one(1),
        SeatSet::one(0),
        changing_buttons,
    );
    assert_eq!(same_seat.session.receive(bytes, 0), DatagramReceipt::Dropped);
    assert_eq!(receiver.session.receive(bytes, 0), DatagramReceipt::Accepted);
}

#[test]
fn noise_and_flipped_bits_never_panic() {
    let (mut receiver, mut sender) = peers();
    let datagram = real_datagram(&mut sender);
    let mut random = Random::new(11);
    for _ in 0..2_000 {
        let length = random.new_int(0, DATAGRAM_CAPACITY as i32 + 8) as usize;
        let noise: Vec<u8> = (0..length).map(|_| random.new_int(0, 255) as u8).collect();
        receiver.session.receive(&noise, 0);
    }
    for index in 0..datagram.len() {
        for bit in 0..8 {
            let mut flipped = datagram.as_slice().to_vec();
            flipped[index] ^= 1 << bit;
            receiver.session.receive(&flipped, 0);
        }
    }
    // Extreme ticks in a well-formed header: the sender's, what it received, what it compared,
    // and the first sent.
    let mut extreme = datagram.as_slice().to_vec();
    for offset in [8, 12, 16, 20] {
        extreme[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        receiver.session.receive(&extreme, 0);
    }
    // The session still runs, whatever it now believes.
    for step in 0..100 {
        receiver.advance(step * MILLISECONDS_PER_STEP);
    }
    assert!(receiver.session.current_tick() > 0);
}

#[test]
fn an_extreme_checkpoint_never_panics() {
    // The peer of seat 0 chooses the checkpoints; its datagram ends with the one it chose, and
    // no digest yet.
    let settings = SessionSettings::default();
    let mut chooser = Peer::new(settings, SeatSet::one(0), SeatSet::one(1), changing_buttons);
    let mut follower = Peer::new(settings, SeatSet::one(1), SeatSet::one(0), changing_buttons);
    chooser.advance(0);
    let mut bytes = chooser.outgoing.as_slice().to_vec();
    let end = bytes.len();
    for tick in [u32::MAX, u32::MAX - 1, u32::MAX / 2] {
        bytes[end - 4..].copy_from_slice(&tick.to_le_bytes());
        assert_eq!(follower.session.receive(&bytes, 0), DatagramReceipt::Accepted);
    }
    for step in 0..100 {
        follower.advance(step * MILLISECONDS_PER_STEP);
    }
}

/// Where the flags lie: after the version and the match identifier.
const FLAGS_BYTE: usize = 5;
const CHECKPOINT_FLAG: u8 = 1;
const DIGEST_FLAG: u8 = 2;
const TICK_BYTES: usize = 4;
const DIGEST_BYTES: usize = 8;

/// `datagram` with its checkpoint replaced by `tick` and `digest`.
fn with_checkpoint(datagram: &DatagramBytes, tick: u32, digest: Option<u64>) -> Vec<u8> {
    let mut bytes = datagram.as_slice().to_vec();
    let flags = bytes[FLAGS_BYTE];
    let mut trailer = 0;
    if flags & CHECKPOINT_FLAG != 0 {
        trailer += TICK_BYTES;
    }
    if flags & DIGEST_FLAG != 0 {
        trailer += DIGEST_BYTES;
    }
    bytes.truncate(bytes.len() - trailer);
    bytes[FLAGS_BYTE] = CHECKPOINT_FLAG | if digest.is_some() { DIGEST_FLAG } else { 0 };
    bytes.extend_from_slice(&tick.to_le_bytes());
    if let Some(digest) = digest {
        bytes.extend_from_slice(&digest.to_le_bytes());
    }
    bytes
}

#[test]
fn impossible_checkpoints_are_reported_and_a_desync_is_still_found() {
    const INTERVAL: u32 = 10;
    const PARTED_AT: u32 = 300;
    let settings = SessionSettings {
        digest_interval: INTERVAL,
        ..SessionSettings::default()
    };
    // The peer of seat 0 chooses the checkpoints; the other follows.
    let mut chooser = Peer::new(settings, SeatSet::one(0), SeatSet::one(1), changing_buttons);
    let mut follower = Peer::new(settings, SeatSet::one(1), SeatSet::one(0), changing_buttons);
    follower.simulation.differs_from_tick = Some(PARTED_AT);
    let mut transport = ScriptedTransport::new(12, TransportScript::PERFECT);
    connect(&mut transport, &mut chooser.desk, &mut follower.desk);
    for _ in 0..100 {
        step(&mut transport, &mut chooser, &mut follower, false);
    }
    // The newest checkpoint may still wait for the chooser's digest; the one before it was
    // compared, or the chooser would not have moved on.
    let compared = follower.digests[follower.digests.len() - 2];
    let honest = chooser.outgoing;
    let now = transport.steps() * MILLISECONDS_PER_STEP;
    let forged = [
        // Off the interval.
        with_checkpoint(&honest, compared.tick + 2, Some(1)),
        // Far in the past, and the one just compared again.
        with_checkpoint(&honest, INTERVAL - 1, Some(2)),
        with_checkpoint(&honest, compared.tick, Some(compared.digest ^ 1)),
        // Far in the future, and at the end of time.
        with_checkpoint(&honest, 1_000 * INTERVAL - 1, None),
        with_checkpoint(&honest, u32::MAX, Some(3)),
        // Near enough to be adopted, replacing the open checkpoint. Its digest is left out: a
        // forged digest of a checkpoint is a difference, as it should be.
        with_checkpoint(&honest, follower.session.current_tick() + 3 * INTERVAL - 1, None),
    ];
    for bytes in &forged {
        assert_eq!(follower.session.receive(bytes, now), DatagramReceipt::Accepted);
        assert_eq!(
            chooser.session.receive(bytes, now),
            DatagramReceipt::Dropped,
            "not its seats"
        );
    }
    for _ in 0..500 {
        step(&mut transport, &mut chooser, &mut follower, false);
    }
    let events = |peer: &Peer| peer.events().into_iter().map(|(_, event)| event).collect::<Vec<_>>();
    let follower_events = events(&follower);
    let misbehaved = follower_events
        .iter()
        .filter(|event| **event == SessionEvent::PeerMisbehaved);
    assert_eq!(misbehaved.count(), 1, "{follower_events:?}");
    for peer_events in [follower_events, events(&chooser)] {
        let out_of_sync: Vec<_> = peer_events
            .iter()
            .filter_map(|event| match event {
                SessionEvent::OutOfSync { tick, .. } => Some(*tick),
                _ => None,
            })
            .collect();
        assert_eq!(out_of_sync.len(), 1, "{peer_events:?}");
        assert!(out_of_sync[0] >= PARTED_AT);
    }
}
