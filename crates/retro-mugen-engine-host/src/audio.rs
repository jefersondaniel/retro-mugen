//! Plays the sounds and music retro-mugen-game asks for, and unloads them from the
//! engine once nothing will play them again.
//!
//! Music plays in one engine audio group and every sound in another, so the settings' volumes
//! reach what is already playing: each play keeps its own volume, and the group multiplies it.

use std::collections::HashMap;
use std::sync::Arc;

use engine::prelude::*;
use engine::{Assets, Audio};
use mugen_config::{Stereo, Volumes};
use mugen_fight::PlayerInSlot;
use mugen_file_system::normalize;
use mugen_sounds::{MusicDefinition, SoundFile, SoundId};
use retro_mugen_game::{FightSoundChannel, FightSoundPlay, SoundBank};

/// Music asked for, until it has loaded and started.
struct Music {
    definition: MusicDefinition,
    sound: Sound,
    volume: f32,
    playback: Option<PlaybackHandle>,
}

/// A sound of a bank.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SoundKey {
    bank: SoundBank,
    sound: SoundId,
}

/// An engine sound made from a bank's sound, and its last playback.
#[derive(Clone, Copy)]
struct LoadedSound {
    sound: Sound,
    last_playback: Option<PlaybackHandle>,
    /// What its decoded samples take.
    bytes: u64,
}

/// What plays on a channel, with what it was started with, so that a new pan changes that and
/// nothing else.
#[derive(Clone, Copy)]
struct ChannelPlayback {
    playback: PlaybackHandle,
    params: PlayParams,
    /// The volume it was asked for, before [`shared_between_speakers`] shares it out.
    volume: f32,
}

/// The loudest a sound's own volume, and either speaker's share of it, plays: twice as loud as it
/// was recorded. Follows Ikemen-GO, whose sounds play at a gain of at most 2 and whose speakers
/// each get at most 2.
const LOUDEST_GAIN: f32 = 2.0;
/// The pans of sounds fully to the left and fully to the right.
const FULL_LEFT: f32 = -1.0;
const FULL_RIGHT: f32 = 1.0;

/// What an engine voice is told to play: its volume, and its pan by the engine's own rule.
#[derive(Clone, Copy, PartialEq, Debug)]
struct VoiceLevels {
    volume: f32,
    pan: f32,
}

/// A sound's volume and pan as the engine voice is to play them.
///
/// Follows Ikemen-GO: each speaker gets the sound's volume times one plus the pan towards its
/// side, so a centred sound plays at its full volume on both speakers, a sound panned fully to
/// one side plays twice as loud on that side and not at all on the other, and in between the
/// shares change evenly. The volume is kept between 0 and [`LOUDEST_GAIN`], and so is each
/// speaker's share.
///
/// The engine plays the louder speaker at the voice's volume and lowers the other by the pan:
/// panned right by `pan`, the left speaker plays `1 - pan` of the volume. So the voice is given
/// the louder speaker's share as its volume, and as its pan what lowers the other speaker to its
/// own share.
fn shared_between_speakers(volume: f32, pan: f32) -> VoiceLevels {
    let gain = volume.clamp(0.0, LOUDEST_GAIN);
    let pan = pan.clamp(FULL_LEFT, FULL_RIGHT);
    let left = (gain * (1.0 - pan)).min(LOUDEST_GAIN);
    let right = (gain * (1.0 + pan)).min(LOUDEST_GAIN);
    let louder = left.max(right);
    if louder <= 0.0 {
        return VoiceLevels { volume: 0.0, pan: 0.0 };
    }
    let engine_pan = if right >= left {
        1.0 - left / right
    } else {
        right / left - 1.0
    };
    VoiceLevels {
        volume: louder,
        pan: engine_pan,
    }
}

/// What plays as `playing` goes on at `heard_pan`, already turned by `ReverseStereo`, from where it
/// is, at the volume and pitch it started with. Nothing changes once it has ended.
fn pan_playback(audio: &mut Audio, playing: &mut ChannelPlayback, heard_pan: f32) -> anyhow::Result<()> {
    if audio.playback_status(playing.playback) == PlaybackStatus::Stopped {
        return Ok(());
    }
    let voice = shared_between_speakers(playing.volume, heard_pan);
    playing.params = playing.params.volume(voice.volume).pan(voice.pan);
    audio.set_params(playing.playback, playing.params)?;
    Ok(())
}

/// How many one-shots of a fight are kept before finished ones are let go. A fight rarely has
/// more sounding at once, so the list doesn't grow past it while it plays.
const KEPT_FIGHT_ONE_SHOTS: usize = 64;
/// How many of a fight's channels are kept with what they play before those whose sound has
/// ended are let go. A fight rarely has more sounding on channels at once, so the map doesn't
/// grow past it while it plays.
const KEPT_FIGHT_CHANNELS: usize = 64;

pub struct AudioPlayer {
    /// The group music plays in, at the settings' music gain.
    music_group: AudioGroupId,
    /// The group every sound plays in, the motif's, storyboards' and fights' alike, at the
    /// settings' sound gain.
    sound_group: AudioGroupId,
    /// The volumes the groups were last set to, so the same volumes aren't set again.
    volumes: Option<Volumes>,
    /// `None` for a sound that is missing or broken, so it is not tried
    /// again.
    sounds: HashMap<SoundKey, Option<LoadedSound>>,
    music: Option<Music>,
    /// Sounds of released banks, unloaded once they have finished playing.
    releasing: Vec<LoadedSound>,
    /// What each of a fight's channels is playing, by its player and number. Follows Ikemen-GO,
    /// whose channels belong to a player's `ID`: a player that takes the slot of one that has
    /// gone has channels of its own, and what that one still plays stays in reach of its own
    /// channel, as a tick run again after a late input may stop or pan it. Those whose sound has
    /// ended are let go once there are [`KEPT_FIGHT_CHANNELS`].
    channels: HashMap<FightSoundChannel, ChannelPlayback>,
    /// `mugen.cfg`'s stereo, of which only `ReverseStereo` is the player's to apply: the game
    /// works the rest into the pans it asks for.
    stereo: Stereo,
    /// A fight's looping sounds, which don't end on their own.
    fight_loops: Vec<PlaybackHandle>,
    /// A fight's one-shots, so stopping every sound reaches each copy of one played again before
    /// it ended. Those that have ended are let go when the list is full.
    fight_one_shots: Vec<PlaybackHandle>,
    /// Whether the music is paused: state code asserting `NoMusic` pauses it.
    music_paused: bool,
}

impl AudioPlayer {
    /// Makes the music's and the sounds' groups, which play at full volume until
    /// [`AudioPlayer::set_volumes`].
    pub fn new(audio: &mut Audio) -> anyhow::Result<Self> {
        Ok(Self {
            music_group: audio.create_group()?,
            sound_group: audio.create_group()?,
            volumes: None,
            sounds: HashMap::new(),
            music: None,
            releasing: Vec::new(),
            channels: HashMap::with_capacity(KEPT_FIGHT_CHANNELS),
            stereo: Stereo::UNWRITTEN,
            fight_loops: Vec::new(),
            fight_one_shots: Vec::with_capacity(KEPT_FIGHT_ONE_SHOTS),
            music_paused: false,
        })
    }

    /// The settings' volumes apply from now on, to the music and the sounds already playing too.
    /// Setting a group's volume walks its playbacks, so the same volumes again do nothing.
    pub fn set_volumes(&mut self, audio: &mut Audio, volumes: Volumes) -> anyhow::Result<()> {
        if self.volumes == Some(volumes) {
            return Ok(());
        }
        audio.set_group_volume(self.music_group, volumes.music_gain())?;
        audio.set_group_volume(self.sound_group, volumes.sound_gain())?;
        self.volumes = Some(volumes);
        Ok(())
    }

    /// `mugen.cfg`'s stereo applies to every sound that starts or pans from now on. It is read
    /// once, as the game loads.
    pub fn set_stereo(&mut self, stereo: Stereo) {
        self.stereo = stereo;
    }

    /// Plays a sound of a bank. Sounds are made into engine sounds the
    /// first time they play. A missing or broken sound plays nothing.
    ///
    /// With `restarts`, what still plays of this sound since it was last played stops first, as
    /// `random.move.snd.cancel` asks of the select screen's random move sound. Follows Ikemen-GO,
    /// which stops a sound by its group and number before it plays it again.
    #[allow(clippy::too_many_arguments)]
    pub fn play_sound(
        &mut self,
        audio: &mut Audio,
        bank: SoundBank,
        file: Option<&Arc<SoundFile>>,
        id: SoundId,
        volume: f32,
        pan: f32,
        restarts: bool,
    ) -> anyhow::Result<()> {
        let key = SoundKey { bank, sound: id };
        let Some(loaded) = self.loaded_sound(audio, key, file)? else {
            return Ok(());
        };
        if let (true, Some(before)) = (restarts, loaded.last_playback) {
            audio.stop(before);
        }
        let voice = shared_between_speakers(volume, self.stereo.heard_pan(pan));
        let params = PlayParams::default()
            .volume(voice.volume)
            .pan(voice.pan)
            .group(self.sound_group)
            .one_shot();
        let playback = audio.play(loaded.sound, params)?;
        self.remember_playback(key, playback);
        Ok(())
    }

    /// Plays what a fight asks for. A sound on a channel replaces what is playing there, unless it
    /// has low priority, and then it gives way to it. A sound that is missing or broken plays
    /// nothing and leaves its channel alone.
    pub fn play_fight_sound(
        &mut self,
        audio: &mut Audio,
        file: Option<&Arc<SoundFile>>,
        request: &FightSoundPlay,
    ) -> anyhow::Result<()> {
        let key = SoundKey {
            bank: request.bank,
            sound: request.sound,
        };
        let Some(loaded) = self.loaded_sound(audio, key, file)? else {
            return Ok(());
        };
        if let Some(channel) = request.channel {
            if let Some(playing) = self.playing_on(channel) {
                if request.low_priority && audio.playback_status(playing.playback) == PlaybackStatus::Playing {
                    return Ok(());
                }
                self.stop_fight_playback(audio, playing.playback);
            }
        }
        let voice = shared_between_speakers(request.volume, self.stereo.heard_pan(request.pan));
        let params = PlayParams::default()
            .volume(voice.volume)
            .pan(voice.pan)
            .pitch(request.pitch)
            .group(self.sound_group);
        let params = if request.looping {
            PlayParams {
                looping: true,
                ..params
            }
        } else {
            params.one_shot()
        };
        let playback = audio.play(loaded.sound, params)?;
        self.remember_playback(key, playback);
        if let Some(channel) = request.channel {
            self.keep_channel_playback(
                audio,
                channel,
                ChannelPlayback {
                    playback,
                    params,
                    volume: request.volume,
                },
            );
        }
        if request.looping {
            self.fight_loops.push(playback);
        } else {
            self.keep_fight_one_shot(audio, playback);
        }
        Ok(())
    }

    /// Keeps a fight's one-shot until it ends. The list is pruned only once it is full, so a
    /// play costs nothing more in most ticks.
    fn keep_fight_one_shot(&mut self, audio: &Audio, playback: PlaybackHandle) {
        if self.fight_one_shots.len() >= KEPT_FIGHT_ONE_SHOTS {
            self.fight_one_shots
                .retain(|playing| audio.playback_status(*playing) != PlaybackStatus::Stopped);
        }
        self.fight_one_shots.push(playback);
    }

    /// Keeps what plays on a fight's `channel` now. A channel not kept yet, with the map full,
    /// first lets go of the channels whose sound has ended, so a play costs nothing more in
    /// most ticks and the map makes room only when more play at once than ever before.
    fn keep_channel_playback(&mut self, audio: &Audio, channel: FightSoundChannel, playing: ChannelPlayback) {
        if self.channels.len() >= KEPT_FIGHT_CHANNELS && !self.channels.contains_key(&channel) {
            self.channels
                .retain(|_, kept| audio.playback_status(kept.playback) != PlaybackStatus::Stopped);
        }
        self.channels.insert(channel, playing);
    }

    /// What the sounds played so far take decoded, as the game made them: the engine keeps its
    /// own copies besides.
    pub fn decoded_bytes(&self) -> u64 {
        self.sounds.values().flatten().map(|loaded| loaded.bytes).sum()
    }

    /// The engine sound of a bank's sound, made the first time it is asked for.
    fn loaded_sound(
        &mut self,
        audio: &mut Audio,
        key: SoundKey,
        file: Option<&Arc<SoundFile>>,
    ) -> anyhow::Result<Option<LoadedSound>> {
        if let Some(loaded) = self.sounds.get(&key) {
            return Ok(*loaded);
        }
        let id = key.sound;
        let sound = match file.and_then(|file| file.sample(id)) {
            Some(Ok(sample)) => {
                let bytes = std::mem::size_of_val(sample.samples.as_slice()) as u64;
                let pcm = DecodedPcm::new(sample.sample_rate, sample.channels, sample.samples)?;
                Some((audio.create_sound(SoundPayload::Pcm(pcm))?, bytes))
            }
            Some(Err(error)) => {
                engine::log::warn!("sound {},{}: {error}", id.group, id.number);
                None
            }
            None => None,
        };
        let loaded = sound.map(|(sound, bytes)| LoadedSound {
            sound,
            last_playback: None,
            bytes,
        });
        self.sounds.insert(key, loaded);
        Ok(loaded)
    }

    fn remember_playback(&mut self, key: SoundKey, playback: PlaybackHandle) {
        if let Some(Some(loaded)) = self.sounds.get_mut(&key) {
            loaded.last_playback = Some(playback);
        }
    }

    /// What was last played on `channel`.
    fn playing_on(&self, channel: FightSoundChannel) -> Option<ChannelPlayback> {
        self.channels.get(&channel).copied()
    }

    /// What plays on a fight's channel stops.
    pub fn stop_fight_channel(&mut self, audio: &mut Audio, channel: FightSoundChannel) {
        if let Some(playing) = self.channels.remove(&channel) {
            self.stop_fight_playback(audio, playing.playback);
        }
    }

    /// What plays on a fight's channel goes on at a new pan, from where it is, at the volume and
    /// pitch it started with. Nothing changes when nothing plays there: what played has ended,
    /// or was stopped.
    pub fn pan_fight_channel(&mut self, audio: &mut Audio, channel: FightSoundChannel, pan: f32) -> anyhow::Result<()> {
        let heard_pan = self.stereo.heard_pan(pan);
        match self.channels.get_mut(&channel) {
            Some(playing) => pan_playback(audio, playing, heard_pan),
            None => Ok(()),
        }
    }

    /// What plays on each of a fight's channels of `player` goes on at a new pan, as
    /// [`pan_fight_channel`](Self::pan_fight_channel) pans one.
    pub fn pan_fight_channels_of(&mut self, audio: &mut Audio, player: PlayerInSlot, pan: f32) -> anyhow::Result<()> {
        let heard_pan = self.stereo.heard_pan(pan);
        for (channel, playing) in self.channels.iter_mut() {
            if channel.player == player {
                pan_playback(audio, playing, heard_pan)?;
            }
        }
        Ok(())
    }

    /// Stops a playback of a fight, which isn't a loop to stop any more.
    fn stop_fight_playback(&mut self, audio: &mut Audio, playing: PlaybackHandle) {
        audio.stop(playing);
        self.fight_loops.retain(|looping| *looping != playing);
    }

    /// Every sound of a fight still playing stops, as `StopSnd` with channel -1 and a new round
    /// do, every copy of it, and stays loaded.
    pub fn stop_fight_sounds(&mut self, audio: &mut Audio) {
        for playing in self.fight_loops.drain(..).chain(self.fight_one_shots.drain(..)) {
            audio.stop(playing);
        }
        // Each was a loop or a one-shot, and has stopped with them.
        self.channels.clear();
    }

    /// A fight's sounds are let go as the fight ends. Follows Ikemen-GO, which cuts every sound
    /// of a match as it ends: each of its sounds still playing stops, looping or not, its channels
    /// are cleared, and the sounds of the fight's, the common and every character's banks are
    /// unloaded at the next [`update`](Self::update). The menus' sounds play on.
    pub fn release_fight_sounds(&mut self, audio: &mut Audio) {
        self.stop_fight_sounds(audio);
        let releasing = &mut self.releasing;
        self.sounds.retain(|key, loaded| {
            if !is_fight_bank(key.bank) {
                return true;
            }
            releasing.extend(loaded.take());
            false
        });
    }

    /// Starts music, or lets the music playing go on.
    ///
    /// Music goes on playing between screens when it is the same file and both it and the music
    /// asked for loop, as `system.def`'s documentation says; it then plays at the volume asked
    /// for, from where it is, with the loop points it started with. Otherwise the music playing
    /// stops and the music asked for starts from its beginning: another file, or the same file
    /// where either doesn't loop. The same file is the same path, whatever the case of its
    /// letters, as Ikemen-GO compares them. Music without a file stops the music.
    pub fn play_music(
        &mut self,
        assets: &mut Assets,
        audio: &mut Audio,
        music: &MusicDefinition,
        volume: f32,
    ) -> anyhow::Result<()> {
        if let Some(playing) = &mut self.music {
            let continues =
                playing.definition.looping && music.looping && same_music_file(&playing.definition.path, &music.path);
            if continues {
                playing.volume = volume;
                if let Some(playback) = playing.playback {
                    let parameters = PlayParams::default().volume(volume).group(self.music_group).looped();
                    audio.set_params(playback, parameters)?;
                }
                return Ok(());
            }
        }
        self.stop_music(audio);
        if music.path.trim().is_empty() {
            return Ok(());
        }
        self.music = Some(Music {
            definition: music.clone(),
            sound: assets.load_audio(&music.path),
            volume,
            playback: None,
        });
        Ok(())
    }

    /// Pauses the music, or lets it go on from where it was. Music that starts while paused
    /// starts paused.
    pub fn set_music_paused(&mut self, audio: &mut Audio, paused: bool) -> anyhow::Result<()> {
        if self.music_paused == paused {
            return Ok(());
        }
        self.music_paused = paused;
        if let Some(music) = &self.music {
            if let Some(playback) = music.playback {
                let done = if paused {
                    audio.pause(playback)
                } else {
                    audio.resume(playback)
                };
                if let Err(error) = done {
                    engine::log::warn!(
                        "music {} could not be paused or resumed: {error}",
                        music.definition.path
                    );
                }
            }
        }
        Ok(())
    }

    /// Stops the music and unloads it: music files are large, and the next
    /// music asked for is usually another file.
    pub fn stop_music(&mut self, audio: &mut Audio) {
        if let Some(music) = self.music.take() {
            if let Some(playback) = music.playback {
                audio.stop(playback);
            }
            unload_music(audio, &music);
        }
    }

    /// Lets go of a bank's sounds: none of them will be asked for again. A
    /// sound still playing is unloaded once it ends, so it is not cut.
    pub fn release_bank(&mut self, bank: SoundBank) {
        let releasing = &mut self.releasing;
        self.sounds.retain(|key, loaded| {
            if key.bank != bank {
                return true;
            }
            releasing.extend(loaded.take());
            false
        });
    }

    /// Unloads the released sounds that have finished playing.
    fn unload_finished_sounds(&mut self, audio: &mut Audio) -> anyhow::Result<()> {
        let mut index = 0;
        while index < self.releasing.len() {
            let loaded = self.releasing[index];
            let playing = loaded
                .last_playback
                .is_some_and(|playback| audio.playback_status(playback) != PlaybackStatus::Stopped);
            if playing {
                index += 1;
            } else {
                audio.unload_sound(loaded.sound)?;
                self.releasing.swap_remove(index);
            }
        }
        Ok(())
    }

    /// Starts music whose file has finished loading, and unloads released
    /// sounds that have finished. Music that is missing, can't be read or can't be played plays
    /// nothing, with a warning, and the game goes on.
    pub fn update(&mut self, audio: &mut Audio) -> anyhow::Result<()> {
        if !self.releasing.is_empty() {
            self.unload_finished_sounds(audio)?;
        }
        let music_group = self.music_group;
        let Some(music) = &mut self.music else { return Ok(()) };
        if music.playback.is_some() {
            return Ok(());
        }
        // A handle the engine no longer knows is music that won't load.
        match audio.sound_status(music.sound).unwrap_or(ResourceStatus::Stale) {
            ResourceStatus::Ready => {
                let parameters = PlayParams::default().volume(music.volume).group(music_group);
                match start_music(audio, music, parameters) {
                    Some(playback) => {
                        if self.music_paused {
                            if let Err(error) = audio.pause(playback) {
                                engine::log::warn!("music {} could not be paused: {error}", music.definition.path);
                            }
                        }
                        music.playback = Some(playback);
                    }
                    None => {
                        unload_music(audio, music);
                        self.music = None;
                    }
                }
            }
            ResourceStatus::Failed | ResourceStatus::Stale => {
                // The engine's reason, such as an OGG with more channels than it plays.
                match audio.sound_error(music.sound).ok().flatten() {
                    Some(error) => engine::log::warn!("music {} could not be loaded: {error}", music.definition.path),
                    None => engine::log::warn!("music {} could not be loaded", music.definition.path),
                }
                unload_music(audio, music);
                self.music = None;
            }
            ResourceStatus::Loading | ResourceStatus::Installing => {}
        }
        Ok(())
    }
}

/// Plays music that has loaded, looping as its definition says. The engine refuses a loop region
/// that reaches past the end of a sound it loaded whole, and doesn't say how long the sound is
/// before it is played, so a refused loop is given up for the next one, each with a warning:
/// from the loop start to the end of the music, as a streamed sound loops when its loop end lies
/// past its end; then the whole music. `None`, with a warning, when even that can't play.
fn start_music(audio: &mut Audio, music: &Music, parameters: PlayParams) -> Option<PlaybackHandle> {
    let definition = &music.definition;
    let whole = parameters.looped();
    let start = definition.loop_start.unwrap_or(0);
    let own_loop = match definition.loop_end {
        Some(end) => LoopRegion::frames(start..end).ok(),
        None if definition.loop_start.is_some() => LoopRegion::frames(start..).ok(),
        None => None,
    };
    // Only a loop end can lie past the end where the loop start doesn't.
    let loop_to_the_end = definition.loop_end.and_then(|_| LoopRegion::frames(start..).ok());
    let attempts = if definition.looping {
        [
            own_loop.map(|region| whole.loop_region(region)),
            loop_to_the_end.map(|region| whole.loop_region(region)),
            Some(whole),
        ]
    } else {
        [Some(parameters), None, None]
    };
    let mut attempts = attempts.into_iter().flatten().peekable();
    while let Some(attempt) = attempts.next() {
        let error = match audio.play(music.sound, attempt) {
            Ok(playback) => return Some(playback),
            Err(error) => error,
        };
        match attempts.peek() {
            Some(next) if next.loop_region.is_some() => engine::log::warn!(
                "music {}: {error}; it loops from frame {start} to its end",
                definition.path
            ),
            Some(_) => engine::log::warn!("music {}: {error}; it loops whole", definition.path),
            None => engine::log::warn!("music {} could not be played: {error}", definition.path),
        }
    }
    None
}

/// Whether `bank` holds a fight's sounds: the fight's own, the common ones and its characters'.
fn is_fight_bank(bank: SoundBank) -> bool {
    match bank {
        SoundBank::Fight | SoundBank::Common | SoundBank::Character(_) => true,
        SoundBank::Motif | SoundBank::Logo | SoundBank::Storyboard => false,
    }
}

/// Whether music paths `first` and `second` name the same file: the same path once its
/// separators are made alike and its `.` and `..` resolved, whatever the case of its letters.
/// Follows Ikemen-GO.
/// Asked once a music request, never a frame.
fn same_music_file(first: &str, second: &str) -> bool {
    normalize(first).to_lowercase() == normalize(second).to_lowercase()
}

/// Unloads music; a handle the engine no longer knows is only warned of.
fn unload_music(audio: &mut Audio, music: &Music) {
    if let Err(error) = audio.unload_sound(music.sound) {
        engine::log::warn!("music {} could not be unloaded: {error}", music.definition.path);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::rc::Rc;
    use std::sync::{Mutex, Once};

    use engine::host::RuntimeBuilder;
    use engine::log::{Level, Log, Metadata, Record};
    use engine::{
        AudioBackend, BackendInstall, BackendPlay, BackendPlaybackId, BackendResume, BackendSoundId, BackendStartGate,
    };

    use super::*;

    const SOUND: SoundId = SoundId::new(1, 0);

    /// What the backend was asked to play: each voice's volume, pan, looping and loop region, in
    /// the order the voices started, how many times a voice playing was changed, and the voices
    /// stopped, paused and resumed, numbered from 1 as they started. It also keeps each PCM
    /// sound's rate and length, to refuse a loop region past its end as the engine's mixer does,
    /// and fails every encoded sound's install with `install_error`.
    #[derive(Default)]
    struct Heard {
        volumes: Vec<f32>,
        pans: Vec<f32>,
        looping: Vec<bool>,
        loop_regions: Vec<Option<LoopRegion>>,
        lengths: HashMap<u64, (u32, u64)>,
        failing_installs: Vec<u64>,
        install_error: String,
        changes: usize,
        stopped: Vec<u64>,
        paused: Vec<u64>,
        resumed: Vec<u64>,
    }

    /// An audio backend that plays nothing and keeps what it hears.
    struct RecordingBackend(Rc<RefCell<Heard>>);

    impl AudioBackend for RecordingBackend {
        fn playback_start_gate(&self) -> BackendStartGate {
            BackendStartGate::Open
        }

        fn install_sound(&mut self, sound_id: u64, payload: &SoundPayload) -> engine::Result<BackendInstall> {
            let mut heard = self.0.borrow_mut();
            match payload {
                SoundPayload::Encoded { .. } => {
                    heard.failing_installs.push(sound_id);
                    return Ok(BackendInstall::Pending);
                }
                SoundPayload::Pcm(pcm) => {
                    let frames = (pcm.samples.len() / pcm.channels as usize) as u64;
                    heard.lengths.insert(sound_id, (pcm.sample_rate, frames));
                }
                _ => {}
            }
            Ok(BackendInstall::Ready(BackendSoundId::new(sound_id)))
        }

        fn poll_installs(&mut self) -> Vec<(u64, std::result::Result<BackendSoundId, String>)> {
            let mut heard = self.0.borrow_mut();
            let error = heard.install_error.clone();
            heard
                .failing_installs
                .drain(..)
                .map(|sound| (sound, Err(error.clone())))
                .collect()
        }

        fn play(&mut self, sound: BackendSoundId, params: &PlayParams) -> engine::Result<BackendPlay> {
            let mut heard = self.0.borrow_mut();
            if let (Some(region), Some(&(sample_rate, frames))) = (params.loop_region, heard.lengths.get(&sound.raw()))
            {
                region.frame_range(sample_rate, frames)?;
            }
            heard.looping.push(params.looping);
            heard.loop_regions.push(params.loop_region);
            heard.volumes.push(params.volume);
            heard.pans.push(params.pan);
            Ok(BackendPlay::Started(BackendPlaybackId::new(heard.volumes.len() as u64)))
        }

        fn stop(&mut self, playback: BackendPlaybackId) {
            self.0.borrow_mut().stopped.push(playback.raw());
        }

        fn pause(&mut self, playback: BackendPlaybackId) -> engine::Result<()> {
            self.0.borrow_mut().paused.push(playback.raw());
            Ok(())
        }

        fn resume(&mut self, playback: BackendPlaybackId, _params: &PlayParams) -> engine::Result<BackendResume> {
            self.0.borrow_mut().resumed.push(playback.raw());
            Ok(BackendResume::Resumed)
        }

        fn set_params(&mut self, playback: BackendPlaybackId, params: &PlayParams) -> engine::Result<()> {
            let mut heard = self.0.borrow_mut();
            // Voices are numbered from 1 as they start.
            heard.volumes[playback.raw() as usize - 1] = params.volume;
            heard.pans[playback.raw() as usize - 1] = params.pan;
            heard.changes += 1;
            Ok(())
        }
    }

    fn recording_audio() -> (Audio, Rc<RefCell<Heard>>) {
        let heard = Rc::new(RefCell::new(Heard::default()));
        let backend = Box::new(RecordingBackend(heard.clone()));
        let audio = RuntimeBuilder::new()
            .unwrap()
            .take_audio_with_backend(AudioConfig::default(), backend)
            .unwrap();
        (audio, heard)
    }

    /// A sound bank holding `SOUND`, one silent sample long.
    fn one_sound_file() -> Arc<SoundFile> {
        sound_file(&[SOUND])
    }

    /// A sound file holding the sounds of `ids`, one silent sample each.
    fn sound_file(ids: &[SoundId]) -> Arc<SoundFile> {
        let mut wave = Vec::new();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 11025,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(Cursor::new(&mut wave), spec).unwrap();
        writer.write_sample(0i16).unwrap();
        writer.finalize().unwrap();
        // An SND file: a 512-byte header with its signature, the sound count at 16 and the first
        // subheader at 20; then each sound's subheader (next, length, group, number) and WAV file.
        const HEADER_LENGTH: usize = 512;
        const SOUND_COUNT: usize = 16;
        const FIRST_SUBHEADER: usize = 20;
        const SUBHEADER_LENGTH: usize = 16;
        let mut bytes = vec![0u8; HEADER_LENGTH];
        let signature = b"ElecbyteSnd\0";
        bytes[..signature.len()].copy_from_slice(signature);
        bytes[SOUND_COUNT..][..4].copy_from_slice(&(ids.len() as u32).to_le_bytes());
        bytes[FIRST_SUBHEADER..][..4].copy_from_slice(&(HEADER_LENGTH as u32).to_le_bytes());
        for id in ids {
            let next = (bytes.len() + SUBHEADER_LENGTH + wave.len()) as u32;
            for field in [next, wave.len() as u32, id.group as u32, id.number as u32] {
                bytes.extend_from_slice(&field.to_le_bytes());
            }
            bytes.extend_from_slice(&wave);
        }
        Arc::new(SoundFile::parse(bytes.into()).unwrap())
    }

    fn volumes(master: u8, sound: u8, music: u8) -> Volumes {
        Volumes {
            enabled: true,
            master,
            sound,
            music,
        }
    }

    #[test]
    fn the_settings_volumes_reach_what_plays_and_what_plays_next() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let quiet = volumes(50, 80, 40);
        player.set_volumes(&mut audio, quiet).unwrap();
        assert_eq!(audio.group_volume(player.music_group).unwrap(), quiet.music_gain());

        // Each sound plays at its own volume times the settings' sound gain: the product the
        // game used to work out itself.
        player
            .play_sound(&mut audio, SoundBank::Motif, Some(&file), SOUND, 0.5, 0.0, false)
            .unwrap();
        let fight_sound = FightSoundPlay {
            bank: SoundBank::Common,
            sound: SOUND,
            volume: 0.75,
            pan: 0.0,
            pitch: 1.0,
            looping: true,
            channel: None,
            low_priority: false,
        };
        player.play_fight_sound(&mut audio, Some(&file), &fight_sound).unwrap();
        // Centred, each plays at its full volume on both speakers.
        assert_eq!(
            heard.borrow().volumes,
            [0.5 * quiet.sound_gain(), 0.75 * quiet.sound_gain()]
        );
        assert_eq!(heard.borrow().pans, [0.0, 0.0]);

        // A change reaches the sounds already playing, once.
        let loud = volumes(100, 100, 40);
        player.set_volumes(&mut audio, loud).unwrap();
        assert_eq!(
            heard.borrow().volumes,
            [0.5 * loud.sound_gain(), 0.75 * loud.sound_gain()]
        );
        let changes = heard.borrow().changes;
        assert_eq!(changes, 2);
        player.set_volumes(&mut audio, loud).unwrap();
        assert_eq!(heard.borrow().changes, changes, "the same volumes again change nothing");

        // Sound switched off silences everything.
        player
            .set_volumes(&mut audio, Volumes { enabled: false, ..loud })
            .unwrap();
        assert_eq!(heard.borrow().volumes, [0.0, 0.0]);
        assert_eq!(audio.group_volume(player.music_group).unwrap(), 0.0);
        assert_eq!(audio.group_volume(player.sound_group).unwrap(), 0.0);
    }

    /// Channel `number` of the first player to have the slot `slot`.
    fn channel_of(slot: usize, number: u8) -> FightSoundChannel {
        FightSoundChannel {
            player: PlayerInSlot { slot, id: slot as i32 },
            number,
        }
    }

    fn fight_sound(sound: SoundId, channel: Option<FightSoundChannel>) -> FightSoundPlay {
        FightSoundPlay {
            bank: SoundBank::Common,
            sound,
            volume: 1.0,
            pan: 0.0,
            pitch: 1.0,
            looping: false,
            channel,
            low_priority: false,
        }
    }

    #[test]
    fn a_missing_sound_leaves_its_channel_playing() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let channel = Some(channel_of(0, 2));
        player
            .play_fight_sound(&mut audio, Some(&file), &fight_sound(SOUND, channel))
            .unwrap();
        let missing = SoundId::new(999, 0);
        player
            .play_fight_sound(&mut audio, Some(&file), &fight_sound(missing, channel))
            .unwrap();
        assert_eq!(heard.borrow().volumes.len(), 1, "nothing more played");
        assert!(heard.borrow().stopped.is_empty(), "the first sound goes on");
    }

    #[test]
    fn a_new_pan_moves_what_plays_on_its_channel_without_starting_it_again() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let channel = channel_of(1, 3);
        let looping = FightSoundPlay {
            volume: 0.5,
            pan: -0.25,
            looping: true,
            ..fight_sound(SOUND, Some(channel))
        };
        player.play_fight_sound(&mut audio, Some(&file), &looping).unwrap();
        player.pan_fight_channel(&mut audio, channel, 0.75).unwrap();
        {
            let heard = heard.borrow();
            assert_eq!(heard.volumes.len(), 1, "the sound goes on: nothing starts again");
            assert!(heard.stopped.is_empty());
            // Half the sound's volume on the left and the rest on the right, three quarters to
            // the right: the left plays a quarter of it, the right one and three quarters.
            assert_close(
                speakers(heard.volumes[0], heard.pans[0]),
                Speakers {
                    left: 0.125,
                    right: 0.875,
                },
            );
            assert_eq!(heard.changes, 1);
        }

        // Another player's channel of the same number, and a channel with nothing on it, have
        // nothing to pan.
        let other = channel_of(0, 3);
        player.pan_fight_channel(&mut audio, other, -1.0).unwrap();
        assert_eq!(heard.borrow().changes, 1);
        assert_close(
            speakers(heard.borrow().volumes[0], heard.borrow().pans[0]),
            Speakers {
                left: 0.125,
                right: 0.875,
            },
        );

        // Once it is stopped, a pan reaches nothing.
        player.stop_fight_channel(&mut audio, channel);
        player.pan_fight_channel(&mut audio, channel, -1.0).unwrap();
        assert_eq!(heard.borrow().changes, 1);

        // A sound that plays to its end before the pan comes pans nothing either.
        let one_shot = fight_sound(SOUND, Some(channel));
        player.play_fight_sound(&mut audio, Some(&file), &one_shot).unwrap();
        audio.stop(player.channels[&channel].playback);
        player.pan_fight_channel(&mut audio, channel, -1.0).unwrap();
        assert_eq!(heard.borrow().changes, 1);
    }

    /// Follows Ikemen-GO, whose channels belong to a player: a helper that takes the slot of one
    /// that has gone has channels of its own, so what that one still plays goes on whatever the
    /// new one plays, stops or pans on the same number, and stays in reach of the gone one's own
    /// channel, as a tick run again after a late input, where it is still there, may stop it.
    #[test]
    fn a_player_in_a_slot_taken_again_has_channels_of_its_own() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let gone = channel_of(2, 3);
        let taken_again = FightSoundChannel {
            player: PlayerInSlot { slot: 2, id: 9 },
            number: 3,
        };
        let looping = |channel| FightSoundPlay {
            looping: true,
            ..fight_sound(SOUND, Some(channel))
        };
        player
            .play_fight_sound(&mut audio, Some(&file), &looping(gone))
            .unwrap();
        player
            .play_fight_sound(&mut audio, Some(&file), &looping(taken_again))
            .unwrap();
        assert_eq!(heard.borrow().volumes.len(), 2);
        assert!(heard.borrow().stopped.is_empty(), "the first goes on");

        // A pan of every channel of the new one reaches its own only.
        player
            .pan_fight_channels_of(&mut audio, taken_again.player, 1.0)
            .unwrap();
        assert_eq!(heard.borrow().changes, 1);
        // The gone one's channel still reaches what it plays: voices are numbered from 1.
        player.pan_fight_channel(&mut audio, gone, 1.0).unwrap();
        assert_eq!(heard.borrow().changes, 2);
        player.stop_fight_channel(&mut audio, gone);
        assert_eq!(
            heard.borrow().stopped,
            [1],
            "the first loop stops, the new one's goes on"
        );
        player.stop_fight_channel(&mut audio, taken_again);
        assert_eq!(heard.borrow().stopped, [1, 2]);
    }

    #[test]
    fn channels_whose_sound_has_ended_are_let_go_once_many_are_kept() {
        let (mut audio, _heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let channel_of_helper = |id| FightSoundChannel {
            player: PlayerInSlot { slot: 2, id },
            number: 0,
        };
        // A loop that goes on, then helpers that come and go in its slot, each playing once.
        let looping = FightSoundPlay {
            looping: true,
            ..fight_sound(SOUND, Some(channel_of(1, 0)))
        };
        player.play_fight_sound(&mut audio, Some(&file), &looping).unwrap();
        for id in 1..KEPT_FIGHT_CHANNELS as i32 {
            let channel = channel_of_helper(id);
            player
                .play_fight_sound(&mut audio, Some(&file), &fight_sound(SOUND, Some(channel)))
                .unwrap();
            audio.stop(player.channels[&channel].playback);
        }
        assert_eq!(player.channels.len(), KEPT_FIGHT_CHANNELS);

        let next = channel_of_helper(KEPT_FIGHT_CHANNELS as i32);
        player
            .play_fight_sound(&mut audio, Some(&file), &fight_sound(SOUND, Some(next)))
            .unwrap();
        assert_eq!(player.channels.len(), 2, "the loop and the new sound");
        assert!(player.channels.contains_key(&channel_of(1, 0)));
        assert!(player.channels.contains_key(&next));
    }

    /// What the left and right speakers play of a sound recorded at 1.
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Speakers {
        left: f32,
        right: f32,
    }

    /// What each speaker plays of a voice told `volume` and `pan`, by the engine's rule: the
    /// speaker the voice is panned away from is lowered by the pan, the other plays its volume.
    fn speakers(volume: f32, pan: f32) -> Speakers {
        Speakers {
            left: volume * if pan > 0.0 { 1.0 - pan } else { 1.0 },
            right: volume * if pan < 0.0 { 1.0 + pan } else { 1.0 },
        }
    }

    /// Levels this close are the same: the pan given to the engine is a quotient.
    const CLOSE_LEVELS: f32 = 1e-6;

    fn assert_close(actual: Speakers, expected: Speakers) {
        assert!(
            (actual.left - expected.left).abs() < CLOSE_LEVELS && (actual.right - expected.right).abs() < CLOSE_LEVELS,
            "{actual:?} for {expected:?}"
        );
    }

    #[test]
    fn a_sound_is_shared_between_the_speakers() {
        let heard = |volume: f32, pan: f32| {
            let voice = shared_between_speakers(volume, pan);
            speakers(voice.volume, voice.pan)
        };
        let cases = [
            // Centred: its full volume on both.
            (1.0, 0.0, 1.0, 1.0),
            // Fully to one side: twice as loud there, silent on the other.
            (1.0, 1.0, 0.0, 2.0),
            (1.0, -1.0, 2.0, 0.0),
            // Part of the way: the shares change evenly.
            (1.0, 0.5, 0.5, 1.5),
            (1.0, -0.25, 1.25, 0.75),
            (0.5, 0.5, 0.25, 0.75),
            // A speaker never plays more than twice as loud as the sound was recorded...
            (1.5, 0.5, 0.75, 2.0),
            // ...nor does the sound's own volume go past that.
            (3.0, 0.0, 2.0, 2.0),
            // A pan past a side is that side.
            (1.0, 4.0, 0.0, 2.0),
            // Silence stays silent, wherever it is panned.
            (0.0, 0.3, 0.0, 0.0),
            (-1.0, 0.0, 0.0, 0.0),
        ];
        for (volume, pan, left, right) in cases {
            assert_close(heard(volume, pan), Speakers { left, right });
        }
    }

    #[test]
    fn reversed_stereo_swaps_the_side_of_every_sound_and_pan() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        player.set_stereo(Stereo {
            reversed: true,
            ..Stereo::UNWRITTEN
        });
        let file = one_sound_file();
        // A menu sound asked for on the right plays on the left.
        player
            .play_sound(&mut audio, SoundBank::Motif, Some(&file), SOUND, 1.0, 1.0, false)
            .unwrap();
        // A fight sound asked for half to the left plays half to the right.
        let channel = channel_of(0, 1);
        let request = FightSoundPlay {
            pan: -0.5,
            looping: true,
            ..fight_sound(SOUND, Some(channel))
        };
        player.play_fight_sound(&mut audio, Some(&file), &request).unwrap();
        {
            let heard = heard.borrow();
            assert_close(
                speakers(heard.volumes[0], heard.pans[0]),
                Speakers { left: 2.0, right: 0.0 },
            );
            assert_close(
                speakers(heard.volumes[1], heard.pans[1]),
                Speakers { left: 0.5, right: 1.5 },
            );
        }
        // Panned on to the right, it goes on on the left.
        player.pan_fight_channel(&mut audio, channel, 1.0).unwrap();
        let heard = heard.borrow();
        assert_close(
            speakers(heard.volumes[1], heard.pans[1]),
            Speakers { left: 2.0, right: 0.0 },
        );
    }

    #[test]
    fn a_menu_sound_that_restarts_stops_itself_and_no_other() {
        const OTHER: SoundId = SoundId::new(1, 1);
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = sound_file(&[SOUND, OTHER]);
        let play = |player: &mut AudioPlayer, audio: &mut Audio, sound: SoundId, restarts: bool| {
            player
                .play_sound(audio, SoundBank::Motif, Some(&file), sound, 1.0, 0.0, restarts)
                .unwrap();
        };
        // Voices 1 and 2, each the first of its sound.
        play(&mut player, &mut audio, SOUND, true);
        play(&mut player, &mut audio, OTHER, true);
        assert!(heard.borrow().stopped.is_empty(), "nothing to stop");
        play(&mut player, &mut audio, SOUND, true);
        assert_eq!(heard.borrow().stopped, [1], "the same sound alone");
        play(&mut player, &mut audio, SOUND, false);
        assert_eq!(heard.borrow().stopped, [1], "played over itself");
        // A sound the bank lacks plays nothing and stops nothing.
        play(&mut player, &mut audio, SoundId::new(999, 0), true);
        assert_eq!((heard.borrow().volumes.len(), heard.borrow().stopped.len()), (4, 1));
    }

    #[test]
    fn a_fight_released_stops_its_sounds_and_unloads_them_but_not_the_menus() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        player
            .play_sound(&mut audio, SoundBank::Motif, Some(&file), SOUND, 1.0, 0.0, false)
            .unwrap();
        let looping = FightSoundPlay {
            looping: true,
            ..fight_sound(SOUND, Some(channel_of(0, 0)))
        };
        player.play_fight_sound(&mut audio, Some(&file), &looping).unwrap();
        let one_shot = FightSoundPlay {
            bank: SoundBank::Character(1),
            ..fight_sound(SOUND, None)
        };
        player.play_fight_sound(&mut audio, Some(&file), &one_shot).unwrap();

        player.release_fight_sounds(&mut audio);
        let mut stopped = heard.borrow().stopped.clone();
        stopped.sort_unstable();
        assert_eq!(stopped, [2, 3], "the loop and the one-shot, not the menu's sound");
        assert!(player.channels.is_empty());
        player.update(&mut audio).unwrap();
        assert!(player.releasing.is_empty(), "unloaded once stopped");
        assert_eq!(player.sounds.len(), 1, "the menu's sound stays");
        assert!(player.sounds.contains_key(&SoundKey {
            bank: SoundBank::Motif,
            sound: SOUND
        }));
    }

    #[test]
    fn stopping_every_fight_sound_stops_each_copy() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        // The same sound twice, on no channel: two copies sounding together.
        for _ in 0..2 {
            player
                .play_fight_sound(&mut audio, Some(&file), &fight_sound(SOUND, None))
                .unwrap();
        }
        player.stop_fight_sounds(&mut audio);
        let mut stopped = heard.borrow().stopped.clone();
        stopped.sort_unstable();
        assert_eq!(stopped, [1, 2]);
    }

    #[test]
    fn paused_music_goes_on_from_where_it_was_and_starts_paused() {
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let file = one_sound_file();
        let sample = file.sample(SOUND).unwrap().unwrap();
        let pcm = DecodedPcm::new(sample.sample_rate, sample.channels, sample.samples).unwrap();
        let sound = audio.create_sound(SoundPayload::Pcm(pcm)).unwrap();
        // Music whose file has loaded starts at the next update; while paused, it starts paused.
        player.set_music_paused(&mut audio, true).unwrap();
        player.music = Some(Music {
            definition: MusicDefinition {
                path: "stage.ogg".into(),
                volume: 100,
                looping: true,
                loop_start: None,
                loop_end: None,
            },
            sound,
            volume: 1.0,
            playback: None,
        });
        player.update(&mut audio).unwrap();
        assert_eq!(heard.borrow().volumes.len(), 1);
        assert_eq!(heard.borrow().paused, [1]);

        player.set_music_paused(&mut audio, false).unwrap();
        assert_eq!(heard.borrow().resumed, [1]);
        player.set_music_paused(&mut audio, true).unwrap();
        player.set_music_paused(&mut audio, true).unwrap();
        assert_eq!(heard.borrow().paused, [1, 1], "pausing again does nothing more");
        assert!(heard.borrow().stopped.is_empty(), "paused, not stopped");
    }

    /// Keeps the warnings logged, for the tests that look for theirs by the music's path.
    struct Warnings(Mutex<Vec<String>>);

    impl Log for Warnings {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &Record<'_>) {
            if record.level() == Level::Warn {
                self.0.lock().unwrap().push(record.args().to_string());
            }
        }

        fn flush(&self) {}
    }

    static WARNINGS: Warnings = Warnings(Mutex::new(Vec::new()));

    /// The warnings logged so far that name `path`. Tests run side by side, so each looks only
    /// for its own music's path.
    fn warnings_about(path: &str) -> Vec<String> {
        static LOGGER: Once = Once::new();
        LOGGER.call_once(|| {
            if engine::log::set_logger(&WARNINGS).is_ok() {
                engine::log::set_max_level(engine::log::LevelFilter::Warn);
            }
        });
        WARNINGS
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|warning| warning.contains(path))
            .cloned()
            .collect()
    }

    /// Music of `frames` silent mono frames at 11,025 Hz, loaded and ready, with these loop
    /// points.
    fn ready_music(
        audio: &mut Audio,
        path: &str,
        frames: usize,
        loop_start: Option<u64>,
        loop_end: Option<u64>,
    ) -> Music {
        let pcm = DecodedPcm::new(11025, 1, vec![0; frames]).unwrap();
        Music {
            definition: MusicDefinition {
                path: path.into(),
                volume: 100,
                looping: true,
                loop_start,
                loop_end,
            },
            sound: audio.create_sound(SoundPayload::Pcm(pcm)).unwrap(),
            volume: 1.0,
            playback: None,
        }
    }

    #[test]
    fn music_whose_loop_ends_past_its_end_loops_from_its_start_to_its_end() {
        warnings_about("");
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        player.music = Some(ready_music(&mut audio, "sound/short-end.mp3", 100, Some(10), Some(200)));
        player.update(&mut audio).unwrap();
        assert_eq!(heard.borrow().loop_regions, [Some(LoopRegion::frames(10..).unwrap())]);
        assert!(player.music.as_ref().unwrap().playback.is_some(), "the music plays");
        let warnings = warnings_about("sound/short-end.mp3");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("200"), "{warnings:?}");
    }

    #[test]
    fn music_whose_loop_starts_past_its_end_loops_whole() {
        warnings_about("");
        let (mut audio, heard) = recording_audio();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        player.music = Some(ready_music(
            &mut audio,
            "sound/short-start.mp3",
            100,
            Some(150),
            Some(200),
        ));
        player.update(&mut audio).unwrap();
        assert_eq!(heard.borrow().loop_regions, [None]);
        assert_eq!(heard.borrow().looping, [true]);
        assert!(player.music.as_ref().unwrap().playback.is_some(), "the music plays");
        assert_eq!(
            warnings_about("sound/short-start.mp3").len(),
            2,
            "one warning for each region given up"
        );
    }

    #[test]
    fn music_that_fails_to_load_says_why_and_the_game_goes_on() {
        warnings_about("");
        let (mut audio, heard) = recording_audio();
        heard.borrow_mut().install_error = "OGG Vorbis with 6 channels: the engine plays mono and stereo".into();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        let sound = audio
            .create_sound(SoundPayload::Encoded {
                bytes: vec![0; 4],
                mime: "audio/ogg",
            })
            .unwrap();
        audio.prepare().unwrap();
        player.music = Some(Music {
            definition: MusicDefinition::looping("sound/six-channels.ogg"),
            sound,
            volume: 1.0,
            playback: None,
        });
        player.update(&mut audio).unwrap();
        assert!(player.music.is_none());
        assert_eq!(
            warnings_about("sound/six-channels.ogg"),
            ["music sound/six-channels.ogg could not be loaded: OGG Vorbis with 6 channels: the engine plays mono and stereo"]
        );
    }

    /// An audio player's engine audio and assets, from one runtime.
    fn recording_audio_and_assets() -> (Audio, Assets, Rc<RefCell<Heard>>) {
        let heard = Rc::new(RefCell::new(Heard::default()));
        let mut runtime = RuntimeBuilder::new().unwrap();
        let audio = runtime
            .take_audio_with_backend(AudioConfig::default(), Box::new(RecordingBackend(heard.clone())))
            .unwrap();
        let assets = runtime.take_assets().unwrap();
        (audio, assets, heard)
    }

    fn music_of(path: &str, looping: bool) -> MusicDefinition {
        MusicDefinition {
            path: path.into(),
            volume: 100,
            looping,
            loop_start: None,
            loop_end: None,
        }
    }

    #[test]
    fn looping_music_of_the_same_file_goes_on_at_the_volume_asked_for() {
        let (mut audio, mut assets, heard) = recording_audio_and_assets();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        player.music = Some(ready_music(&mut audio, "sound/title.ogg", 100, Some(10), Some(50)));
        player.update(&mut audio).unwrap();
        assert_eq!(heard.borrow().volumes, [1.0]);

        // Written another way, it is the same file.
        let again = MusicDefinition {
            loop_start: Some(20),
            ..music_of("./Sound\\Title.OGG", true)
        };
        player.play_music(&mut assets, &mut audio, &again, 0.5).unwrap();
        let heard = heard.borrow();
        assert!(heard.stopped.is_empty(), "it goes on");
        assert_eq!(heard.volumes, [0.5], "at the volume asked for, nothing started again");
        assert_eq!(heard.loop_regions, [Some(LoopRegion::frames(10..50).unwrap())]);
        let music = player.music.as_ref().unwrap();
        assert_eq!(music.definition.loop_start, Some(10), "with the loop it started with");
        assert_eq!(music.volume, 0.5);
    }

    #[test]
    fn music_starts_again_unless_both_it_and_the_music_asked_for_loop() {
        let (mut audio, mut assets, heard) = recording_audio_and_assets();
        let mut player = AudioPlayer::new(&mut audio).unwrap();
        player.music = Some(ready_music(&mut audio, "sound/title.ogg", 100, None, None));
        player.update(&mut audio).unwrap();

        // The same file, not looping: the music stops, and starts from its beginning.
        let once = music_of("sound/title.ogg", false);
        player.play_music(&mut assets, &mut audio, &once, 1.0).unwrap();
        assert_eq!(heard.borrow().stopped, [1]);
        let music = player.music.as_ref().unwrap();
        assert_eq!(music.definition, once);
        assert!(music.playback.is_none(), "it starts once loaded");
        let first_load = music.sound;

        // Looping music after music that doesn't loop starts again too.
        let looping = music_of("sound/title.ogg", true);
        player.play_music(&mut assets, &mut audio, &looping, 1.0).unwrap();
        let music = player.music.as_ref().unwrap();
        assert_eq!(music.definition, looping);
        assert!(music.sound != first_load, "loaded again");

        // Another file starts in its place.
        let other = music_of("sound/select.ogg", true);
        player.play_music(&mut assets, &mut audio, &other, 1.0).unwrap();
        assert_eq!(player.music.as_ref().unwrap().definition, other);

        // Music without a file stops the music.
        player
            .play_music(&mut assets, &mut audio, &music_of("", true), 1.0)
            .unwrap();
        assert!(player.music.is_none());
    }
}
