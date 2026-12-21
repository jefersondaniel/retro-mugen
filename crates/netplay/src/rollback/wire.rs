//! The wire: one datagram, laid out by hand, little-endian.
//!
//! | Bytes | Field |
//! |---|---|
//! | 1 | [`WIRE_VERSION`] |
//! | 4 | the match identifier ([`SessionSettings::match_identifier`](crate::SessionSettings)) |
//! | 1 | flags: bit 0 says a checkpoint tick ends the datagram, bit 1 that the sender's digest of it follows, bit 2 that the echo is one |
//! | 1 | the seats the sender holds, one bit each |
//! | 1 | the sender's advantage, a signed number of ticks ([`TimeSync`](super::time_sync)) |
//! | 4 | the tick the sender is on: the next it will run |
//! | 4 | the sender's clock: milliseconds since its session began, when it wrote the datagram |
//! | 4 | the echo: the newest clock the sender has from the receiver… |
//! | 2 | …and how many milliseconds it held it before writing this datagram |
//! | 4 | every tick below this has arrived, for the receiver's seats |
//! | 4 | the sender has compared every checkpoint below this tick |
//! | 4 | the first tick whose buttons follow |
//! | 1 | how many ticks' buttons follow, at most [`MAXIMUM_SENT_TICKS`] |
//! | 2 × seats × ticks | the buttons, tick by tick, the sender's seats lowest first |
//! | 4 | if flagged, the open checkpoint: a tick the state after which is compared |
//! | 8 | if flagged, the sender's digest of the state after it |
//!
//! Decoding reads untrusted bytes: anything that is not exactly this is dropped, and nothing
//! indexes past what was received. A datagram of another match is dropped before anything past
//! its identifier is read: a late one from the match before a rematch would otherwise
//! acknowledge buttons of this one that never arrived.
//!
//! The clock and its echo give the round trip without either peer knowing the other's clock: the
//! receiver of an echo takes its clock now, less the clock echoed, less how long the echo was held.

use mugen_input::ButtonSet;

use crate::rollback::checkpoint_exchange::CheckpointNote;
use crate::rollback::seat_set::SeatSet;
use crate::rollback::simulation::INPUT_SEATS;
use crate::transport::DatagramBytes;

/// The version of the wire. A change an older peer would misread raises it; the match key
/// carries it, so peers that differ are never matched.
pub const WIRE_VERSION: u8 = crate::protocol_version::WIRE_PROTOCOL_VERSION_BYTE;

/// The most ticks of buttons one datagram carries. Every tick the other peer has not
/// acknowledged is sent again, oldest first; that is the input delay and a round trip, and this
/// is a second of round trip at 60 ticks a second.
pub const MAXIMUM_SENT_TICKS: usize = 64;

const CHECKPOINT_FLAG: u8 = 1;
const DIGEST_FLAG: u8 = 2;
const ECHO_FLAG: u8 = 4;
const KNOWN_FLAGS: u8 = CHECKPOINT_FLAG | DIGEST_FLAG | ECHO_FLAG;

const BUTTON_BYTES: usize = 2;
const TICK_BYTES: usize = 4;
const IDENTIFIER_BYTES: usize = 4;
const DIGEST_BYTES: usize = 8;
const CLOCK_BYTES: usize = 4;
const HELD_BYTES: usize = 2;

/// Version, identifier, flags, seats, advantage, the sender's tick, its clock, the echo and how
/// long it was held, what it received, what it compared, the first tick sent and how many.
const HEADER_BYTES: usize = 1 + IDENTIFIER_BYTES + 3 + 4 * TICK_BYTES + 2 * CLOCK_BYTES + HELD_BYTES + 1;
const CHECKPOINT_TRAILER_BYTES: usize = TICK_BYTES + DIGEST_BYTES;

/// The longest datagram: every seat's buttons for the most ticks, and a checkpoint.
pub const LARGEST_DATAGRAM: usize =
    HEADER_BYTES + MAXIMUM_SENT_TICKS * INPUT_SEATS * BUTTON_BYTES + CHECKPOINT_TRAILER_BYTES;

/// A datagram longer than this may be split on its way, and one lost part loses all of it.
/// WebRTC data channels keep their messages under about 1200 bytes for that reason.
const UNSPLIT_DATAGRAM: usize = 1200;
const _: () = assert!(LARGEST_DATAGRAM <= UNSPLIT_DATAGRAM);
const _: () = assert!(MAXIMUM_SENT_TICKS <= u8::MAX as usize);

/// A clock of the receiver's, sent back to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ClockEcho {
    /// The receiver's clock, as its newest datagram said it.
    pub(crate) clock_milliseconds: u32,
    /// How long the sender held it before writing the datagram that echoes it.
    pub(crate) held_milliseconds: u16,
}

/// Everything a datagram says but the buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DatagramHeader {
    pub(crate) match_identifier: u32,
    pub(crate) sender_seats: SeatSet,
    pub(crate) sender_advantage: i8,
    pub(crate) sender_tick: u32,
    /// The sender's clock when it wrote the datagram.
    pub(crate) sender_clock_milliseconds: u32,
    pub(crate) echo: Option<ClockEcho>,
    pub(crate) received_until: u32,
    pub(crate) first_input_tick: u32,
    pub(crate) input_ticks: u8,
    pub(crate) checkpoint: CheckpointNote,
}

/// A datagram that decoded, its buttons read where they lie.
pub(crate) struct ReceivedDatagram<'bytes> {
    pub(crate) header: DatagramHeader,
    inputs: &'bytes [u8],
}

impl ReceivedDatagram<'_> {
    /// The buttons of the `seat_position`-th of the sender's seats on the `tick_offset`-th tick
    /// sent.
    pub(crate) fn buttons(&self, tick_offset: usize, seat_position: usize) -> ButtonSet {
        let index = (tick_offset * self.header.sender_seats.count() + seat_position) * BUTTON_BYTES;
        match self.inputs.get(index..index + BUTTON_BYTES) {
            Some(&[low, high]) => ButtonSet::from_bits(u16::from_le_bytes([low, high])),
            _ => ButtonSet::EMPTY,
        }
    }
}

/// Writes a datagram into `out`. `buttons(tick_offset, seat)` gives the buttons sent. A digest
/// without a checkpoint tick is left out.
pub(crate) fn encode(header: &DatagramHeader, buttons: impl Fn(usize, usize) -> ButtonSet, out: &mut DatagramBytes) {
    let checkpoint = header.checkpoint;
    let digest = checkpoint.tick.and(checkpoint.digest);
    let mut flags = 0;
    if checkpoint.tick.is_some() {
        flags |= CHECKPOINT_FLAG;
    }
    if digest.is_some() {
        flags |= DIGEST_FLAG;
    }
    if header.echo.is_some() {
        flags |= ECHO_FLAG;
    }
    let echo = header.echo.unwrap_or(ClockEcho {
        clock_milliseconds: 0,
        held_milliseconds: 0,
    });
    let mut writer = ByteWriter { out, length: 0 };
    writer.byte(WIRE_VERSION);
    writer.bytes(&header.match_identifier.to_le_bytes());
    writer.byte(flags);
    writer.byte(header.sender_seats.bits());
    writer.bytes(&header.sender_advantage.to_le_bytes());
    writer.bytes(&header.sender_tick.to_le_bytes());
    writer.bytes(&header.sender_clock_milliseconds.to_le_bytes());
    writer.bytes(&echo.clock_milliseconds.to_le_bytes());
    writer.bytes(&echo.held_milliseconds.to_le_bytes());
    writer.bytes(&header.received_until.to_le_bytes());
    writer.bytes(&checkpoint.compared_until.to_le_bytes());
    writer.bytes(&header.first_input_tick.to_le_bytes());
    let input_ticks = usize::from(header.input_ticks).min(MAXIMUM_SENT_TICKS);
    writer.byte(input_ticks as u8);
    for tick_offset in 0..input_ticks {
        for seat in header.sender_seats.iter() {
            writer.bytes(&buttons(tick_offset, seat).bits().to_le_bytes());
        }
    }
    if let Some(tick) = checkpoint.tick {
        writer.bytes(&tick.to_le_bytes());
    }
    if let Some(digest) = digest {
        writer.bytes(&digest.to_le_bytes());
    }
    let length = writer.length;
    out.set_length(length);
}

/// Why bytes were not a datagram of this match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DatagramFault {
    /// Of another wire version, or not laid out as one.
    Malformed,
    /// Of another match: one before a rematch, most likely.
    OtherMatch,
}

/// Reads a datagram of the match `match_identifier`, or says why the bytes are not one.
pub(crate) fn decode(bytes: &[u8], match_identifier: u32) -> Result<ReceivedDatagram<'_>, DatagramFault> {
    let mut reader = ByteReader { bytes };
    if reader.byte() != Some(WIRE_VERSION) {
        return Err(DatagramFault::Malformed);
    }
    match reader.number() {
        Some(identifier) if identifier == match_identifier => {}
        Some(_) => return Err(DatagramFault::OtherMatch),
        None => return Err(DatagramFault::Malformed),
    }
    decode_after_identifier(reader, match_identifier).ok_or(DatagramFault::Malformed)
}

/// The rest of [`decode`], past the version and the identifier.
fn decode_after_identifier(mut reader: ByteReader<'_>, match_identifier: u32) -> Option<ReceivedDatagram<'_>> {
    let flags = reader.byte()?;
    if flags & !KNOWN_FLAGS != 0 || (flags & DIGEST_FLAG != 0 && flags & CHECKPOINT_FLAG == 0) {
        return None;
    }
    let sender_seats = SeatSet::from_bits(reader.byte()?).filter(|seats| !seats.is_empty())?;
    let sender_advantage = i8::from_le_bytes([reader.byte()?]);
    let sender_tick = reader.number()?;
    let sender_clock_milliseconds = reader.number()?;
    let echoed_clock = reader.number()?;
    let held_milliseconds = u16::from_le_bytes(reader.take(HELD_BYTES)?.try_into().ok()?);
    let echo = (flags & ECHO_FLAG != 0).then_some(ClockEcho {
        clock_milliseconds: echoed_clock,
        held_milliseconds,
    });
    let received_until = reader.number()?;
    let compared_until = reader.number()?;
    let first_input_tick = reader.number()?;
    let input_ticks = reader.byte()?;
    if usize::from(input_ticks) > MAXIMUM_SENT_TICKS || first_input_tick.checked_add(u32::from(input_ticks)).is_none() {
        return None;
    }
    let inputs = reader.take(usize::from(input_ticks) * sender_seats.count() * BUTTON_BYTES)?;
    let checkpoint_tick = if flags & CHECKPOINT_FLAG != 0 {
        Some(reader.number()?)
    } else {
        None
    };
    let digest = if flags & DIGEST_FLAG != 0 {
        Some(u64::from_le_bytes(reader.take(DIGEST_BYTES)?.try_into().ok()?))
    } else {
        None
    };
    if !reader.bytes.is_empty() {
        return None;
    }
    Some(ReceivedDatagram {
        header: DatagramHeader {
            match_identifier,
            sender_seats,
            sender_advantage,
            sender_tick,
            sender_clock_milliseconds,
            echo,
            received_until,
            first_input_tick,
            input_ticks,
            checkpoint: CheckpointNote {
                tick: checkpoint_tick,
                digest,
                compared_until,
            },
        },
        inputs,
    })
}

/// Writes into a datagram, never past its end: [`LARGEST_DATAGRAM`] fits.
struct ByteWriter<'out> {
    out: &'out mut DatagramBytes,
    length: usize,
}

impl ByteWriter<'_> {
    fn byte(&mut self, byte: u8) {
        self.bytes(&[byte]);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        if let Some(room) = self.out.capacity_mut().get_mut(self.length..end) {
            room.copy_from_slice(bytes);
            self.length = end;
        }
    }
}

/// Reads from the front of untrusted bytes; each read is nothing once they run out.
struct ByteReader<'bytes> {
    bytes: &'bytes [u8],
}

impl<'bytes> ByteReader<'bytes> {
    fn take(&mut self, length: usize) -> Option<&'bytes [u8]> {
        if self.bytes.len() < length {
            return None;
        }
        let (taken, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|taken| taken[0])
    }

    /// A tick, a clock, or the match identifier: four bytes.
    fn number(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(TICK_BYTES)?.try_into().ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any match.
    const MATCH: u32 = 0x0102_0304;
    /// Where the flags and the seats lie.
    const FLAGS_BYTE: usize = 1 + IDENTIFIER_BYTES;
    const SEATS_BYTE: usize = FLAGS_BYTE + 1;

    fn every_seat() -> SeatSet {
        (0..INPUT_SEATS).fold(SeatSet::EMPTY, SeatSet::with)
    }

    fn largest_header() -> DatagramHeader {
        DatagramHeader {
            match_identifier: MATCH,
            sender_seats: every_seat(),
            sender_advantage: -3,
            sender_tick: 1_000,
            sender_clock_milliseconds: 16_683,
            echo: Some(ClockEcho {
                clock_milliseconds: 16_540,
                held_milliseconds: 9,
            }),
            received_until: 990,
            first_input_tick: 950,
            input_ticks: MAXIMUM_SENT_TICKS as u8,
            checkpoint: CheckpointNote {
                tick: Some(959),
                digest: Some(0x0123_4567_89ab_cdef),
                compared_until: 930,
            },
        }
    }

    fn buttons(tick_offset: usize, seat: usize) -> ButtonSet {
        ButtonSet::from_bits((tick_offset * INPUT_SEATS + seat) as u16)
    }

    fn largest() -> DatagramBytes {
        let mut out = DatagramBytes::new();
        encode(&largest_header(), buttons, &mut out);
        out
    }

    #[test]
    fn reads_back_the_largest_datagram() {
        let out = largest();
        assert_eq!(out.as_slice().len(), LARGEST_DATAGRAM);
        let received = decode(out.as_slice(), MATCH).unwrap();
        assert_eq!(received.header, largest_header());
        for tick_offset in 0..MAXIMUM_SENT_TICKS {
            for seat in 0..INPUT_SEATS {
                assert_eq!(received.buttons(tick_offset, seat), buttons(tick_offset, seat));
            }
        }
    }

    #[test]
    fn reads_back_a_checkpoint_without_a_digest_and_none_and_no_echo() {
        for (tick, digest) in [(Some(29), None), (None, None)] {
            let header = DatagramHeader {
                echo: None,
                checkpoint: CheckpointNote {
                    tick,
                    digest,
                    compared_until: 0,
                },
                input_ticks: 1,
                ..largest_header()
            };
            let mut out = DatagramBytes::new();
            encode(&header, buttons, &mut out);
            assert_eq!(decode(out.as_slice(), MATCH).unwrap().header, header);
        }
    }

    #[test]
    fn drops_another_match() {
        assert_eq!(
            decode(largest().as_slice(), MATCH + 1).err(),
            Some(DatagramFault::OtherMatch)
        );
    }

    #[test]
    fn drops_what_is_cut_short_or_runs_long() {
        let out = largest();
        let bytes = out.as_slice();
        for length in 0..bytes.len() {
            assert!(
                decode(&bytes[..length], MATCH).err() == Some(DatagramFault::Malformed),
                "cut at {length}"
            );
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert_eq!(decode(&longer, MATCH).err(), Some(DatagramFault::Malformed));
    }

    #[test]
    fn drops_unknown_versions_flags_and_seats() {
        let out = largest();
        let cases = [
            (0, WIRE_VERSION + 1),
            (FLAGS_BYTE, 0b1000),
            (FLAGS_BYTE, DIGEST_FLAG),
            (SEATS_BYTE, 0),
            (SEATS_BYTE, 1 << INPUT_SEATS),
        ];
        for (index, value) in cases {
            let mut bytes = out.as_slice().to_vec();
            bytes[index] = value;
            let fault = decode(&bytes, MATCH).err();
            assert_eq!(fault, Some(DatagramFault::Malformed), "byte {index} = {value}");
        }
    }
}
