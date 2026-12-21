//! [`ReplayRecord`]: a match as it can be played again: its key, its description and every seat's
//! confirmed buttons on every tick.

use mugen_input::ButtonSet;
use netplay_protocol::MatchKey;
use serde::{Deserialize, Serialize};

use crate::match_flow::match_description::MatchDescription;
use crate::rollback::{ConfirmedInput, INPUT_SEATS};

/// The most ticks a record keeps: half an hour at 60 ticks a second, longer than any match.
/// Eight bytes a tick, so under a megabyte in memory; the encoded form takes about a byte per
/// seat and tick when the buttons are few.
pub const MAXIMUM_REPLAY_TICKS: u32 = 108_000;

/// Room made when a record is made: five minutes at 60 ticks a second, so that a match of usual
/// length never grows it while it is fought.
const RESERVED_REPLAY_TICKS: usize = 18_000;

/// The version of the encoded form, first in it.
const REPLAY_FORMAT_VERSION: u16 = 1;

/// The description and the confirmed buttons of every tick from 0, fed as the session confirms
/// them. Its growth is bounded by [`MAXIMUM_REPLAY_TICKS`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReplayRecord {
    key: MatchKey,
    description: MatchDescription,
    /// Each tick's buttons, by seat, as [`ButtonSet::bits`].
    ticks: Vec<[u16; INPUT_SEATS]>,
}

/// Why a confirmed tick could not be added.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReplayError {
    /// The tick is past the next one: ticks between were never given, and the session no longer
    /// keeps them.
    Gap { expected: u32, given: u32 },
    /// The record holds [`MAXIMUM_REPLAY_TICKS`].
    Full,
}

/// Bytes that are no replay record of this version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MalformedReplay;

/// The encoded form, written from a record without copying it.
#[derive(Serialize)]
struct ReplayFormToWrite<'record> {
    format_version: u16,
    key: &'record MatchKey,
    description: &'record MatchDescription,
    ticks: &'record [[u16; INPUT_SEATS]],
}

/// The encoded form, read back.
#[derive(Deserialize)]
struct ReplayFormToRead {
    format_version: u16,
    key: MatchKey,
    description: MatchDescription,
    ticks: Vec<[u16; INPUT_SEATS]>,
}

impl ReplayRecord {
    /// An empty record of the match `description` describes, played with `key`.
    pub fn new(key: MatchKey, description: MatchDescription) -> Self {
        Self {
            key,
            description,
            ticks: Vec::with_capacity(RESERVED_REPLAY_TICKS),
        }
    }

    pub fn key(&self) -> &MatchKey {
        &self.key
    }

    pub fn description(&self) -> &MatchDescription {
        &self.description
    }

    /// How many ticks it holds, which is also the next tick it takes.
    pub fn tick_count(&self) -> u32 {
        self.ticks.len() as u32
    }

    /// Every seat's buttons on `tick`, if the record holds it.
    pub fn buttons(&self, tick: u32) -> Option<[ButtonSet; INPUT_SEATS]> {
        let bits = self.ticks.get(tick as usize)?;
        Some(bits.map(ButtonSet::from_bits))
    }

    /// Adds one confirmed tick. A tick the record already holds is passed over, so the same
    /// ticks may be given twice.
    pub fn append(&mut self, input: ConfirmedInput) -> Result<(), ReplayError> {
        let expected = self.tick_count();
        if input.tick < expected {
            return Ok(());
        }
        if input.tick > expected {
            return Err(ReplayError::Gap {
                expected,
                given: input.tick,
            });
        }
        if expected >= MAXIMUM_REPLAY_TICKS {
            return Err(ReplayError::Full);
        }
        self.ticks.push(input.buttons.map(ButtonSet::bits));
        Ok(())
    }

    /// Adds confirmed ticks in order, as
    /// [`RollbackSession::confirmed_inputs`](crate::RollbackSession::confirmed_inputs) gives
    /// them: `record.append_all(session.confirmed_inputs(record.tick_count()..u32::MAX))`. Stops
    /// at the first that cannot be added.
    pub fn append_all(&mut self, inputs: impl IntoIterator<Item = ConfirmedInput>) -> Result<(), ReplayError> {
        inputs.into_iter().try_for_each(|input| self.append(input))
    }

    pub fn encode(&self) -> Vec<u8> {
        let form = ReplayFormToWrite {
            format_version: REPLAY_FORMAT_VERSION,
            key: &self.key,
            description: &self.description,
            ticks: &self.ticks,
        };
        postcard::to_allocvec(&form).expect("a replay is made of types postcard always encodes")
    }

    /// The record `bytes` hold: of this format version, with nothing after it, a description a
    /// session takes and at most [`MAXIMUM_REPLAY_TICKS`] ticks.
    pub fn decode(bytes: &[u8]) -> Result<Self, MalformedReplay> {
        let (form, rest) = postcard::take_from_bytes::<ReplayFormToRead>(bytes).map_err(|_| MalformedReplay)?;
        let well_formed = rest.is_empty()
            && form.format_version == REPLAY_FORMAT_VERSION
            && form.description.has_valid_settings()
            && form.ticks.len() <= MAXIMUM_REPLAY_TICKS as usize;
        if !well_formed {
            return Err(MalformedReplay);
        }
        Ok(Self {
            key: form.key,
            description: form.description,
            ticks: form.ticks,
        })
    }
}
