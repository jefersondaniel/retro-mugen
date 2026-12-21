//! [`FightSound`]: a sound a tick asks for, for whoever shows the fight to play,
//! [`FightSoundPan`]: a new pan for one already playing, [`FightSoundChannel`]: one of a
//! player's channels, and [`SoundSource`]: what a sound sounds from while it plays.

use mugen_sounds::SoundId;

use crate::{FightState, PlayerInSlot};

/// The screen width `PanningWidth` is measured against: a sound's place is turned into pixels of
/// a screen this wide, so fights of any size pan alike.
const REFERENCE_WIDTH: f32 = 320.0;
/// A sound `PanningWidth` over this from the middle is wholly on one side.
const PANNING_WIDTH_PER_SIDE: f32 = 2.0;
pub(crate) const PERCENT: f32 = 100.0;
/// The channel of a player's voice by custom, which stops when the player is hit or knocked out.
pub(crate) const VOICE_CHANNEL: u8 = 0;

/// Which file a sound comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FightSoundFile {
    /// `fight.def`'s `common.snd`: what states name with an `F` in front of its numbers, and
    /// the sounds of hits.
    Common,
    /// `fight.def`'s `snd`: the fight screen's own, such as a level of power reached.
    FightScreen,
    /// The fight's character at this index's.
    Character(usize),
}

/// What a sound sounds from while it plays.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SoundSource {
    /// A player: `offset` game units right of `player`, toward where it faced as the sound was
    /// asked for. While the sound plays, its place is worked out again every tick from where that
    /// player is on screen ([`FightState::sound_source_x`] and [`FightState::followed_sound_x`]),
    /// so it follows the player and the camera; once the player is gone, from where it was last.
    /// Follows Ikemen-GO, whose sounds find their emitter again on each tick.
    Player { player: PlayerInSlot, offset: f64 },
    /// A place on the screen, which it keeps while it plays: an `abspan`, and the fight's own
    /// sounds.
    Screen,
}

/// One of a player's channels, 0 to 31, which plays one sound at a time. A player's channels are
/// its own, told apart by player rather than by slot: a helper that takes the slot of one that
/// has gone has channels of its own, and what that one still plays goes on out of their reach.
/// Follows Ikemen-GO, whose channels belong to a player's `ID`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FightSoundChannel {
    /// The player whose channel it is.
    pub player: PlayerInSlot,
    pub number: u8,
}

/// A sound a tick asked for. A tick can run again after a late input, and what it asks then is the
/// same value, so what plays them knows it has already played it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FightSound {
    /// The tick that asked.
    pub tick: u32,
    pub file: FightSoundFile,
    pub sound: SoundId,
    /// The channel of the player who asked that it plays on, which takes one sound at a time.
    /// `None` plays over everything.
    pub channel: Option<FightSoundChannel>,
    /// Plays only if its channel isn't busy.
    pub low_priority: bool,
    /// From 0.0 for silence, and 1.0 for how it was recorded.
    pub volume: f32,
    /// `freqmul`.
    pub frequency_multiplier: f32,
    pub looping: bool,
    /// How far right of the middle of the screen it sounds from as it starts, in game units:
    /// what its pan is worked out from then, with the `mugen.cfg` of whoever hears it (see
    /// [`pan`](Self::pan)). From there, one from a player follows it while it plays, and one from
    /// the screen keeps its pan ([`source`](Self::source)), until a [`FightSoundPan`] changes it.
    pub screen_x: i32,
    /// What it sounds from while it plays.
    pub source: SoundSource,
    /// Where among the tick's sounds and pans a player asked for it, from 0: a pan reaches
    /// what plays on its channel once the sounds asked before it have started, and before
    /// those asked after it. [`AFTER_EVERY_REQUEST`] for the fight's own, which play on no
    /// channel a pan reaches.
    pub order: u16,
}

/// The [`order`](FightSound::order) of a sound no player asked for.
pub const AFTER_EVERY_REQUEST: u16 = u16::MAX;

/// Which sounds a stop silences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StoppedSounds {
    /// What plays on one of a player's channels.
    Channel(FightSoundChannel),
    /// Every sound of the fight: every player's, the hits' and the fight screen's.
    All,
}

/// Sounds a tick asked to stop. A sound asked for earlier in the same tick that a stop silences
/// is taken back instead, so a tick's stops come before its sounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FightSoundStop {
    /// The tick that asked.
    pub tick: u32,
    pub stopped: StoppedSounds,
}

impl FightSoundStop {
    /// Whether it silences `sound`.
    pub fn silences(&self, sound: &FightSound) -> bool {
        match self.stopped {
            StoppedSounds::All => true,
            StoppedSounds::Channel(channel) => sound.channel == Some(channel),
        }
    }
}

impl FightSound {
    /// From -1.0 on the left to 1.0 on the right. `mugen.cfg`'s `StereoEffects` switched off
    /// centres every sound; otherwise its `PanningWidth` sets how soon a sound reaches a side.
    pub fn pan(&self, game_width: u32, stereo_effects: bool, panning_width: i32) -> f32 {
        if stereo_effects {
            pan_at(self.screen_x, game_width, panning_width)
        } else {
            0.0
        }
    }
}

/// `SndPan`: the sound on one of a player's channels, or on each of them, pans to a new place, and
/// goes on playing from where it was. Nothing happens where nothing plays. A tick that runs again
/// asks for the same value, as it does for sounds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FightSoundPan {
    /// The tick that asked.
    pub tick: u32,
    /// The player whose channels it pans.
    pub player: PlayerInSlot,
    /// The number of the channel it pans, or `None` for every one of the player's, as `SndPan`
    /// with a channel below 0 pans them.
    pub channel: Option<u8>,
    /// How far right of the middle of the screen it sounds from now, in game units.
    pub screen_x: i32,
    /// What it sounds from from now on: a `pan` from the player, whom the sound follows from
    /// there; an `abspan` from the screen, where it stays. Follows Ikemen-GO.
    pub source: SoundSource,
    /// Where among the tick's sounds and pans it was asked for (see [`FightSound::order`]).
    pub order: u16,
}

impl FightSoundPan {
    /// Whether it pans what plays on `channel`.
    pub fn reaches(&self, channel: FightSoundChannel) -> bool {
        self.player == channel.player && self.channel.is_none_or(|number| number == channel.number)
    }

    /// From -1.0 on the left to 1.0 on the right, with `mugen.cfg`'s `PanningWidth`. Follows
    /// Ikemen-GO: `StereoEffects` switched off centres it, as it centres every sound.
    pub fn pan(&self, game_width: u32, stereo_effects: bool, panning_width: i32) -> f32 {
        if stereo_effects {
            pan_at(self.screen_x, game_width, panning_width)
        } else {
            0.0
        }
    }
}

/// How far right of the middle of the screen a sound `offset` game units right of a player at
/// `player_x` across the stage sounds from, with the camera looking at `camera_x`, in whole game
/// units: the nearest. Follows Ikemen-GO, which works a sound's position out to the end before
/// anything is made whole. A sound asked for and one that follows its player are placed alike.
pub(crate) fn sound_screen_x(player_x: f64, offset: f64, camera_x: f64) -> i32 {
    (player_x - camera_x + offset).round() as i32
}

impl FightState {
    /// Where `player` is across the stage, in game units, for the sounds that follow it
    /// ([`SoundSource::Player`]): none once it has gone from its slot.
    pub fn sound_source_x(&self, player: PlayerInSlot) -> Option<f64> {
        let slot = player.in_fight(&self.players)?;
        Some(self.players[slot].position.x)
    }

    /// How far right of the middle of the screen a sound that follows a player sounds from on this
    /// tick, in whole game units: `offset` game units right of where the player is across the
    /// stage, `source_x`, as the camera looks now. The same rule places a sound as it is asked
    /// for.
    pub fn followed_sound_x(&self, source_x: f64, offset: f64) -> i32 {
        sound_screen_x(source_x, offset, self.camera.position().x)
    }
}

/// The pan of a sound `x` game units from the middle of a screen `game_width` wide, with a
/// `PanningWidth` of `panning_width`.
///
/// The middle of the screen is the middle of the pan, as one of M.U.G.E.N 1.0's developers
/// measured it (post #17):
/// https://web.archive.org/web/20141230125551/http://elecbyte.com/forum/index.php?action=printpage;topic=1362.0
///
/// The slope is our own rule: `x` is measured in pixels of a screen 320 wide and pans in a straight
/// line, wholly to a side half a `PanningWidth` from the middle; the default 240 reaches a side 40
/// pixels inside its edge. A width of 0 or less pans nothing.
/// Ikemen-GO has no `PanningWidth`: by default it pans 30 percent at the screen's edge.
fn pan_at(x: i32, game_width: u32, panning_width: i32) -> f32 {
    if panning_width <= 0 || game_width == 0 {
        return 0.0;
    }
    let reference_x = x as f32 * REFERENCE_WIDTH / game_width as f32;
    (reference_x * PANNING_WIDTH_PER_SIDE / panning_width as f32).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `PanningWidth` the stock `mugen.cfg` writes.
    const STOCK_WIDTH: i32 = 240;

    #[test]
    fn the_middle_doesnt_pan_the_sides_do_and_a_wider_screen_pans_the_same() {
        assert_eq!(pan_at(0, 320, STOCK_WIDTH), 0.0);
        assert_eq!(pan_at(60, 320, STOCK_WIDTH), 0.5);
        assert_eq!(pan_at(-60, 320, STOCK_WIDTH), -0.5);
        assert_eq!(pan_at(120, 320, STOCK_WIDTH), 1.0);
        assert_eq!(pan_at(160, 320, STOCK_WIDTH), 1.0, "no further than a side");
        assert_eq!(pan_at(240, 1280, STOCK_WIDTH), 0.5, "the same place on a wider screen");
    }

    #[test]
    fn a_wider_panning_width_pans_less_and_none_pans_nothing() {
        assert_eq!(pan_at(60, 320, 480), 0.25);
        assert_eq!(pan_at(60, 320, 60), 1.0, "a narrow one reaches a side soon");
        assert_eq!(pan_at(60, 320, 0), 0.0);
        assert_eq!(pan_at(60, 320, -10), 0.0);
    }

    #[test]
    fn without_stereo_effects_a_sound_and_a_snd_pan_are_centred() {
        let sound = FightSound {
            tick: 0,
            file: FightSoundFile::Common,
            sound: SoundId::new(5, 0),
            channel: None,
            low_priority: false,
            volume: 1.0,
            frequency_multiplier: 1.0,
            looping: false,
            screen_x: 60,
            source: SoundSource::Player {
                player: PlayerInSlot { slot: 0, id: 0 },
                offset: 0.0,
            },
            order: 0,
        };
        assert_eq!(sound.pan(320, true, STOCK_WIDTH), 0.5);
        assert_eq!(sound.pan(320, false, STOCK_WIDTH), 0.0);
        let snd_pan = FightSoundPan {
            tick: 0,
            player: PlayerInSlot { slot: 0, id: 0 },
            channel: Some(1),
            screen_x: -60,
            source: SoundSource::Screen,
            order: 0,
        };
        assert_eq!(snd_pan.pan(320, true, STOCK_WIDTH), -0.5);
        assert_eq!(snd_pan.pan(320, false, STOCK_WIDTH), 0.0);
    }

    #[test]
    fn a_pan_reaches_its_players_channel_or_every_one_of_them_and_no_one_elses() {
        let player = PlayerInSlot { slot: 2, id: 7 };
        let channel = |player, number| FightSoundChannel { player, number };
        let pan = |channel| FightSoundPan {
            tick: 0,
            player,
            channel,
            screen_x: 0,
            source: SoundSource::Screen,
            order: 0,
        };
        assert!(pan(Some(3)).reaches(channel(player, 3)));
        assert!(!pan(Some(3)).reaches(channel(player, 4)));
        assert!(pan(None).reaches(channel(player, 4)), "every one of its channels");
        let earlier_in_its_slot = PlayerInSlot { slot: 2, id: 5 };
        assert!(
            !pan(None).reaches(channel(earlier_in_its_slot, 3)),
            "a player gone from its slot"
        );
    }
}
