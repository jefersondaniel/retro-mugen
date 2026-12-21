//! [`FollowedSounds`]: the sounds playing on players' channels, of which those that follow a
//! player are given a new pan whenever their player moves on screen.

use mugen_fight::{
    FightSound, FightSoundChannel, FightSoundPan, FightSoundStop, FightState, PlayerInSlot, SoundSource, StoppedSounds,
    AFTER_EVERY_REQUEST, MOST_PLAYER_SLOTS,
};

/// How many channels a player has: the fight hands over sounds and pans on channels 0 to 31
/// only, the ones `PlaySnd` and `SndPan` can name.
const CHANNELS_OF_A_PLAYER: usize = 32;
/// The most sounds known at once, one on each channel of each slot a fight can have: the room
/// the list is made with, so that nothing a tick hands over makes it grow.
const MOST_FOLLOWED: usize = MOST_PLAYER_SLOTS * CHANNELS_OF_A_PLAYER;

/// The player a sound follows, and how far right of that player it sounds from.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FollowedPlayer {
    player: PlayerInSlot,
    offset: f64,
    /// Where that player was across the stage when last seen, in game units: kept once it has
    /// gone, as the sound goes on from there. Not known until a tick after it was first followed.
    source_x: Option<f64>,
}

impl FollowedPlayer {
    /// The player a sound from `source` follows: none for one from the screen.
    fn of(source: SoundSource) -> Option<Self> {
        match source {
            SoundSource::Player { player, offset } => Some(Self {
                player,
                offset,
                source_x: None,
            }),
            SoundSource::Screen => None,
        }
    }
}

/// A sound on one of a player's channels.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ChannelSound {
    /// The channel it plays on.
    channel: FightSoundChannel,
    /// The player it follows; `None` for one that keeps its place on the screen.
    followed: Option<FollowedPlayer>,
    /// Where it was last placed, from the middle of the screen, in game units: a new pan is given
    /// only when it moves.
    screen_x: i32,
}

/// The sounds playing on players' channels, one for each channel, so that the pans of those that
/// follow a player ([`SoundSource::Player`]) can be worked out again after every tick, and a
/// `SndPan` of every channel of a player reaches those that play. A sound on no channel keeps the
/// pan it starts with: once it plays, nothing can reach it. Our own limit; in Ikemen-GO every
/// sound follows its player.
///
/// A sound is let go of when another starts on its channel, when its channel or every sound is
/// stopped, and when a round starts. One that ends on its own stays until then: the pans given
/// to its channel reach nothing. A sound that starts on a channel of a player also takes the place
/// of what a player that had the slot before still plays on that channel's number, which plays on
/// where it was last placed, out of reach. Our own limit, so that the list holds a sound for each
/// channel of each slot at most ([`MOST_FOLLOWED`]); a copy keeps that room, and a tick never makes
/// it grow.
#[derive(PartialEq, Debug)]
pub(crate) struct FollowedSounds {
    playing: Vec<ChannelSound>,
}

impl Default for FollowedSounds {
    fn default() -> Self {
        Self {
            playing: Vec::with_capacity(MOST_FOLLOWED),
        }
    }
}

impl Clone for FollowedSounds {
    /// Keeps the room for every channel, which a derived copy would cut to what plays now.
    fn clone(&self) -> Self {
        let mut playing = Vec::with_capacity(self.playing.capacity().max(MOST_FOLLOWED));
        playing.extend_from_slice(&self.playing);
        Self { playing }
    }
}

impl FollowedSounds {
    /// What stands in for the list while it is moved out for a moment: it has no room, so
    /// making it allocates nothing.
    pub(crate) const MOVED_OUT: Self = Self { playing: Vec::new() };

    /// `sound` was handed over to play: on a channel, it takes the place of what played on that
    /// channel's number in its slot, and is followed when it comes from a player.
    pub(crate) fn started(&mut self, sound: &FightSound) {
        let Some(channel) = sound.channel else {
            return;
        };
        debug_assert!(
            channel.player.slot < MOST_PLAYER_SLOTS && usize::from(channel.number) < CHANNELS_OF_A_PLAYER,
            "{channel:?} is past the room made for followed sounds"
        );
        self.playing.retain(|playing| {
            playing.channel.player.slot != channel.player.slot || playing.channel.number != channel.number
        });
        self.playing.push(ChannelSound {
            channel,
            followed: FollowedPlayer::of(sound.source),
            screen_x: sound.screen_x,
        });
    }

    /// `pan` (`SndPan`) was handed over: what plays on the channels it reaches follows the player
    /// from the place it gives, or, from the screen, stays there.
    pub(crate) fn panned(&mut self, pan: &FightSoundPan) {
        for playing in self.playing.iter_mut().filter(|playing| pan.reaches(playing.channel)) {
            playing.followed = FollowedPlayer::of(pan.source);
            playing.screen_x = pan.screen_x;
        }
    }

    /// `stop` was handed over: what it silences is followed no more.
    pub(crate) fn stopped(&mut self, stop: &FightSoundStop) {
        match stop.stopped {
            StoppedSounds::All => self.playing.clear(),
            StoppedSounds::Channel(channel) => self.playing.retain(|playing| playing.channel != channel),
        }
    }

    /// Every sound was stopped, as a round starts.
    pub(crate) fn stopped_every_sound(&mut self) {
        self.playing.clear();
    }

    /// After a tick of `fight`: where each sound followed sounds from now, worked out again from
    /// where its player is on screen as the sound's start was. A pan is given to `carry_out` for
    /// each that moved.
    pub(crate) fn follow(&mut self, fight: &FightState, mut carry_out: impl FnMut(&FightSoundPan)) {
        // The requests of the tick that ran say it is the one before the fight's.
        let tick = fight.tick.saturating_sub(1);
        for playing in &mut self.playing {
            let Some(followed) = &mut playing.followed else {
                continue;
            };
            if let Some(x) = fight.sound_source_x(followed.player) {
                followed.source_x = Some(x);
            }
            let Some(source_x) = followed.source_x else {
                continue;
            };
            let screen_x = fight.followed_sound_x(source_x, followed.offset);
            if screen_x == playing.screen_x {
                continue;
            }
            playing.screen_x = screen_x;
            carry_out(&FightSoundPan {
                tick,
                player: playing.channel.player,
                channel: Some(playing.channel.number),
                screen_x,
                source: SoundSource::Player {
                    player: followed.player,
                    offset: followed.offset,
                },
                order: AFTER_EVERY_REQUEST,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_fight::FightSoundFile;
    use mugen_sounds::SoundId;

    use super::*;

    /// A sound on `channel` of the player in `slot` with `id` that follows that player.
    fn followed_sound(slot: usize, id: i32, channel: u8) -> FightSound {
        let player = PlayerInSlot { slot, id };
        FightSound {
            tick: 0,
            file: FightSoundFile::Common,
            sound: SoundId::new(1, 0),
            channel: Some(FightSoundChannel {
                player,
                number: channel,
            }),
            low_priority: false,
            volume: 1.0,
            frequency_multiplier: 1.0,
            looping: true,
            screen_x: 0,
            source: SoundSource::Player { player, offset: 0.0 },
            order: 0,
        }
    }

    #[test]
    fn a_sound_on_every_channel_of_every_slot_fits_in_the_room_it_is_made_with_and_a_copy_keeps_it() {
        let mut followed = FollowedSounds::default();
        let room = followed.playing.capacity();
        assert!(room >= MOST_FOLLOWED);
        // Twice over: the second sound on a channel takes the place of the first, and the third
        // time a player that took the slot after the first puts its own in their place.
        for id in [0, 0, 1] {
            for slot in 0..MOST_PLAYER_SLOTS {
                for channel in 0..CHANNELS_OF_A_PLAYER as u8 {
                    followed.started(&followed_sound(slot, id, channel));
                }
            }
        }
        assert_eq!(followed.playing.len(), MOST_FOLLOWED);
        assert_eq!(followed.playing.capacity(), room, "it never grew");

        let copy = followed.clone();
        assert_eq!(copy, followed);
        assert!(copy.playing.capacity() >= MOST_FOLLOWED);
        let mut empty_copy = FollowedSounds::default().clone();
        assert!(
            empty_copy.playing.capacity() >= MOST_FOLLOWED,
            "a copy of an empty list keeps the room"
        );
        let room = empty_copy.playing.capacity();
        empty_copy.started(&followed_sound(0, 0, 0));
        assert_eq!(empty_copy.playing.capacity(), room);
    }

    #[test]
    fn a_pan_of_every_channel_reaches_what_plays_on_the_players_and_a_stop_its_own() {
        let mut followed = FollowedSounds::default();
        let (first, second) = (followed_sound(0, 0, 1), followed_sound(0, 0, 2));
        let others = followed_sound(1, 1, 1);
        for sound in [first, second, others] {
            followed.started(&sound);
        }
        let player = PlayerInSlot { slot: 0, id: 0 };
        followed.panned(&FightSoundPan {
            tick: 0,
            player,
            channel: None,
            screen_x: 40,
            source: SoundSource::Screen,
            order: 0,
        });
        let places: Vec<(usize, Option<i32>)> = followed
            .playing
            .iter()
            .map(|playing| (playing.channel.player.slot, playing.followed.map(|_| playing.screen_x)))
            .collect();
        assert_eq!(
            places,
            [(0, None), (0, None), (1, Some(0))],
            "both stay at 40, unfollowed"
        );
        assert!(followed.playing[..2].iter().all(|playing| playing.screen_x == 40));

        // A stop of a channel of a player that had the slot before reaches nothing here.
        let earlier = FightSoundChannel {
            player: PlayerInSlot { slot: 1, id: 0 },
            number: 1,
        };
        followed.stopped(&FightSoundStop {
            tick: 0,
            stopped: StoppedSounds::Channel(earlier),
        });
        assert_eq!(followed.playing.len(), 3);
    }
}
