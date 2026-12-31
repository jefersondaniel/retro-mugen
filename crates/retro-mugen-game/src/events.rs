//! What the game asks the host to do: play a sound, change the music, quit…

use std::time::Duration;

use mugen_config::{PlayerControls, SettingsKey, Stereo, Volumes};
pub use mugen_fight::FightSoundChannel;
use mugen_fight::{
    FightRumble, FightSound, FightSoundFile, FightSoundPan, FightSoundStop, PlayerInSlot, StoppedSounds,
};
use mugen_sounds::{MusicDefinition, SoundId};

use crate::fight_requests::{FightRequests, SoundRequest};
use crate::loading::{CharacterSprites, FightResources, FightSprites, PortraitChange};
use crate::online::LOCAL_DEVICE;
use crate::TickRate;

/// Volumes in M.U.G.E.N files are percentages.
const PERCENT: f32 = 100.0;

/// Storyboard sounds pan from -127 (left) to 127 (right).
const MAXIMUM_PAN: f32 = 127.0;

/// A sound's own volume when it asks for none: as loud as it was recorded.
const FULL_VOLUME: f32 = 1.0;

/// Which sound file a sound comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SoundBank {
    Motif,
    Logo,
    /// The storyboard playing between screens.
    Storyboard,
    /// `fight.def`'s `snd`.
    Fight,
    /// `fight.def`'s `common.snd`.
    Common,
    /// The bank of the fight's character at this index.
    Character(usize),
}

/// A sound a fight asks for, ready to play.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FightSoundPlay {
    pub bank: SoundBank,
    pub sound: SoundId,
    /// The sound's own volume, 1.0 as loud as it was recorded. The settings' volumes aren't in
    /// it: the host applies them to every sound, as [`GameEvent::VolumesChanged`] gives them.
    pub volume: f32,
    /// From -1.0 (left) to 1.0 (right).
    pub pan: f32,
    pub pitch: f32,
    pub looping: bool,
    /// `None` plays over everything.
    pub channel: Option<FightSoundChannel>,
    /// Plays only if its channel isn't busy.
    pub low_priority: bool,
}

/// A player's pads rumbling, as a fight asks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PadRumble {
    /// Whose pads rumble: 0 for the first player's, 1 for the second's.
    pub pad: usize,
    /// How hard each motor runs, from 0 to 1: the large slow one, then the small fast one. Both
    /// 0 stops them.
    pub strong: f32,
    pub weak: f32,
    pub duration: Duration,
}

/// Something the game asks the host to do.
#[derive(Clone, PartialEq, Debug)]
pub enum GameEvent {
    /// Loading finished: the host can size its output and prepare images.
    Loaded,
    PlaySound {
        bank: SoundBank,
        sound: SoundId,
        /// The sound's own volume, from 0.0 to 1.0, without the settings' volumes.
        volume: f32,
        /// From -1.0 (left) to 1.0 (right).
        pan: f32,
        /// Whether what still plays of this same sound stops first, so that it is heard once, from
        /// its start. Otherwise it plays over everything.
        restarts: bool,
    },
    PlayFightSound(FightSoundPlay),
    PlayMusic {
        music: MusicDefinition,
        /// The music's own volume, from 0.0 to 1.0, without the settings' volumes.
        volume: f32,
    },
    StopMusic,
    /// The settings' volumes are these from now on: the host applies them to the music and every
    /// sound, those already playing too. Sent when loading ends and whenever they change.
    VolumesChanged(Volumes),
    /// The logo storyboard has ended and does not show again: the host can
    /// let go of what it made from the logo's files (images, sounds).
    LogoFinished,
    /// The storyboard the screen wants has loaded: its images can be made.
    StoryboardLoaded,
    /// The storyboard that had loaded is let go of.
    StoryboardReleased,
    /// Something couldn't be read, and the game goes on without it.
    Warning(String),
    /// The log of a match as it stands, for the host to keep where a person can find it
    /// (see [`PlayLog`](crate::PlayLog)): sent when a round ends and when the match is
    /// over or left. `number` counts the matches of this run of the game, so a later text
    /// with the same number takes the place of the one before; `finished` says no other
    /// follows.
    PlayLog {
        number: u32,
        text: String,
        finished: bool,
    },
    /// The host can't do something the game requires, and this says what: it can't work in
    /// the background, so no fight will start. Sent once, when the host says so. The host
    /// reports it where it shows errors.
    HostNotSupported(String),
    /// A portrait arrived or left: the host keeps its images in step, and tells the places it
    /// holds a large one for ([`RetroMugenGame::note_held_portraits`](crate::RetroMugenGame::note_held_portraits)).
    Portrait(PortraitChange),
    /// What a fight needs has loaded: the host can prepare what it shows. The
    /// characters' sprites are its to keep, so nothing else holds them.
    FightLoaded(FightSprites),
    /// A fight's files were let go of: the host lets go of what it made from them.
    FightReleased,
    /// Survival's next member of the computer's team has been read into its seat, in place of
    /// the member before, which goes: the host makes its images, and lets go of what it made of
    /// the characters it replaces, their sounds too.
    FightCharactersArrived(Vec<CharacterSprites>),
    /// Every sound of the fight still playing stops: a round has started, or state code asked.
    StopFightSounds,
    /// What plays on a player's channel stops.
    StopFightSound(FightSoundChannel),
    /// What plays on one of a player's channels, or on every one of them for a `channel` of
    /// `None`, goes on from where it is at a new pan, from -1.0 (left) to 1.0 (right). Nothing
    /// playing there, nothing changes.
    PanFightSound {
        player: PlayerInSlot,
        channel: Option<u8>,
        pan: f32,
    },
    /// A player's pads rumble, or stop.
    Rumble(PadRumble),
    /// Each player's controls changed: the host binds them from now on.
    ControlsChanged([PlayerControls; 2]),
    /// `mugen.cfg` has been read: the host hands the text saved under this key, if any, to
    /// [`RetroMugenGame::use_saved_settings`](crate::RetroMugenGame::use_saved_settings). Loading hasn't ended
    /// yet, so the first screen starts with the settings it gives.
    SavedSettingsWanted(SettingsKey),
    /// The host keeps `text` under `key`, so the game starts with these settings from now on.
    SaveSettings {
        key: SettingsKey,
        text: String,
    },
    /// The host lets go of what is saved under this key, so the game starts with `mugen.cfg`'s
    /// settings from now on.
    ForgetSavedSettings(SettingsKey),
    /// Every pad stops rumbling: a fight has ended, or the player turned vibration off.
    StopRumbles,
    /// A fight has started, so portraits don't show any more: the host lets go of
    /// their images.
    PortraitsReleased,
    /// Versus mode went back to the title: the host lets go of what it made for
    /// the session.
    VersusSessionEnded,
    /// An online match went out of sync: a short text report, the versions, the match key, the
    /// tick, the digests and the last confirmed buttons, for the host to keep where a person can
    /// find it and send it on.
    OnlineOutOfSyncReport(String),
    /// An online match ended: its replay, the agreed description and every confirmed tick's
    /// buttons ([`ReplayRecord::encode`](netplay::ReplayRecord::encode)), for the host to keep.
    OnlineReplay(Vec<u8>),
    Quit,
}

/// Where a fight's ticks hand their requests over as the game's events, for the host.
pub(crate) struct FightEvents<'a> {
    pub events: &'a mut Vec<GameEvent>,
    pub fight: &'a FightResources,
    /// The rate the fight runs at, which a rumble's ticks are counted in.
    pub ticks_per_second: u32,
    /// The settings' Gamepad Vibration: off, no rumble is asked of the host.
    pub rumbles: bool,
    /// Online, the seat played here: only its rumbles are felt, on the first device, which plays
    /// it. Offline, every pad's.
    pub rumbling_seat: Option<usize>,
    /// `mugen.cfg`'s stereo, with the settings' Stereo Sound.
    pub stereo: Stereo,
}

impl FightRequests for FightEvents<'_> {
    fn stop_every_sound(&mut self) {
        self.events.push(GameEvent::StopFightSounds);
    }

    fn stop_sound(&mut self, stop: &FightSoundStop) {
        self.events.push(GameEvent::stop_fight_sound(stop));
    }

    fn sound(&mut self, request: SoundRequest) {
        let stereo = self.stereo;
        self.events.push(match request {
            SoundRequest::Play(sound) => GameEvent::play_fight_sound(sound, self.fight, stereo),
            SoundRequest::Pan(pan) => GameEvent::pan_fight_sound(pan, self.fight, stereo),
        });
    }

    /// A rumble lasts its ticks at the fight's rate. Rumbles are rare, so the rate is worked out
    /// for each. Online, the other seat's pad is the other peer's to rumble.
    fn rumble(&mut self, rumble: &FightRumble) {
        if !self.rumbles {
            return;
        }
        let rate = TickRate::new(self.ticks_per_second);
        match self.rumbling_seat {
            None => self.events.push(GameEvent::rumble(rumble, rate)),
            Some(seat) if rumble.pad == seat => {
                let felt_here = FightRumble {
                    pad: LOCAL_DEVICE,
                    ..*rumble
                };
                self.events.push(GameEvent::rumble(&felt_here, rate));
            }
            Some(_) => {}
        }
    }
}

impl GameEvent {
    /// What a fight's sound takes to play, at its own volume, and panned with `stereo`.
    pub fn play_fight_sound(sound: &FightSound, fight: &FightResources, stereo: Stereo) -> Self {
        GameEvent::PlayFightSound(FightSoundPlay {
            bank: match sound.file {
                FightSoundFile::FightScreen => SoundBank::Fight,
                FightSoundFile::Common => SoundBank::Common,
                FightSoundFile::Character(character) => SoundBank::Character(fight.character_sound_bank(character)),
            },
            sound: sound.sound,
            volume: sound.volume,
            pan: sound.pan(fight.player_space.game_width, stereo.effects, stereo.panning_width),
            pitch: sound.frequency_multiplier,
            looping: sound.looping,
            channel: sound.channel,
            low_priority: sound.low_priority,
        })
    }

    /// What a fight's stop takes to carry out.
    pub fn stop_fight_sound(stop: &FightSoundStop) -> Self {
        match stop.stopped {
            StoppedSounds::All => GameEvent::StopFightSounds,
            StoppedSounds::Channel(channel) => GameEvent::StopFightSound(channel),
        }
    }

    /// What a fight's `SndPan` takes to carry out, with `stereo`.
    pub fn pan_fight_sound(pan: &FightSoundPan, fight: &FightResources, stereo: Stereo) -> Self {
        GameEvent::PanFightSound {
            player: pan.player,
            channel: pan.channel,
            pan: pan.pan(fight.player_space.game_width, stereo.effects, stereo.panning_width),
        }
    }

    /// What a fight's rumble takes to carry out, its time in ticks at `rate`, the fight's. A time
    /// below none is none.
    pub fn rumble(rumble: &FightRumble, rate: TickRate) -> Self {
        GameEvent::Rumble(PadRumble {
            pad: rumble.pad,
            strong: rumble.strong,
            weak: rumble.weak,
            duration: rate.duration(rumble.time.max(0) as u32),
        })
    }

    /// Plays a sound as loud as it was recorded, centred.
    pub fn play_sound(bank: SoundBank, sound: SoundId) -> Self {
        GameEvent::PlaySound {
            bank,
            sound,
            volume: FULL_VOLUME,
            pan: 0.0,
            restarts: false,
        }
    }

    /// Plays a sound as loud as it was recorded, centred, from its start: what still plays of it
    /// stops.
    pub fn restart_sound(bank: SoundBank, sound: SoundId) -> Self {
        GameEvent::PlaySound {
            bank,
            sound,
            volume: FULL_VOLUME,
            pan: 0.0,
            restarts: true,
        }
    }

    /// Plays a storyboard sound: `volume` is a percentage, `pan` goes from
    /// -127 to 127. Without `stereo_effects` it plays in the middle, as every sound does.
    pub fn play_storyboard_sound(bank: SoundBank, sound: SoundId, volume: f32, pan: i32, stereo_effects: bool) -> Self {
        let pan = if stereo_effects { pan } else { 0 };
        GameEvent::PlaySound {
            bank,
            sound,
            volume: volume / PERCENT,
            pan: pan as f32 / MAXIMUM_PAN,
            restarts: false,
        }
    }

    /// Plays music at the volume it asks for, a percentage of the
    /// settings' music volume.
    pub fn play_music(music: MusicDefinition) -> Self {
        let volume = music.volume as f32 / PERCENT;
        GameEvent::PlayMusic { music, volume }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_and_storyboard_sounds_carry_their_own_volume_only() {
        let music = MusicDefinition {
            volume: 50,
            ..MusicDefinition::looping("sound/title.mp3")
        };
        let GameEvent::PlayMusic { volume, .. } = GameEvent::play_music(music) else {
            panic!("music")
        };
        assert_eq!(volume, 0.5);
        let GameEvent::PlaySound { volume, pan, .. } =
            GameEvent::play_storyboard_sound(SoundBank::Storyboard, SoundId::new(1, 0), 12.5, -127, true)
        else {
            panic!("a sound")
        };
        assert_eq!((volume, pan), (0.125, -1.0), "fractions kept");
        let centred = GameEvent::play_storyboard_sound(SoundBank::Storyboard, SoundId::new(1, 0), 12.5, -127, false);
        let GameEvent::PlaySound { volume, pan, .. } = centred else {
            panic!("a sound")
        };
        assert_eq!((volume, pan), (0.125, 0.0), "in the middle without stereo effects");
    }
}
