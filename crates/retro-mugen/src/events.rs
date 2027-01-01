//! What the program does for each [`GameEvent`]: the only place where the
//! game's requests become engine effects (viewport, window size, images,
//! sound, music, rumble, saved settings, quitting).

use engine::prelude::*;
use engine::HostEffect;
use mugen_config::WindowScaleMode;
use mugen_sprites::SpriteError;
use retro_mugen_engine_host::rumble::rumble_pads;
use retro_mugen_engine_host::saved_settings::{
    forget_saved_settings, read_saved_settings, save_settings, SettingsSave,
};
use retro_mugen_game::{output_size, FightSoundChannel, GameEvent, PortraitChange, SoundBank};

use crate::deferred_preparations::DeferredPreparation;
use crate::RetroMugen;

impl RetroMugen {
    pub(crate) fn handle(&mut self, context: &mut FrameContext<'_>, event: GameEvent) -> anyhow::Result<()> {
        match event {
            GameEvent::Loaded => {
                self.input
                    .bind(context.input_bindings, &self.game.state().settings.controls)?;
                let resources = self.game.resources().expect("loaded");
                self.audio.set_stereo(resources.config.stereo);
                context
                    .renderer
                    .set_present_filter(match resources.config.window_scale_mode {
                        WindowScaleMode::Linear => PresentFilter::Linear,
                        WindowScaleMode::Nearest => PresentFilter::Nearest,
                    });
                let size = output_size(&resources.space);
                context.renderer.set_logical_viewport(ViewportConfig {
                    size: uvec2(size.width, size.height),
                    projection: Projection::Letterbox,
                })?;
                // On the web, the page sizes the canvas and the engine
                // letterboxes the game into it.
                if cfg!(not(target_arch = "wasm32")) {
                    context.host_effects.push(HostEffect::RequestOutputSize {
                        width: size.width,
                        height: size.height,
                    });
                }
                // Decoding every image the screens show now, while nothing
                // animates, keeps that work out of their first frames.
                let prepared = self.presentation.prepare(context.renderer, resources)?;
                self.defer_if_waiting(prepared, DeferredPreparation::Motif);
            }
            GameEvent::PlaySound {
                bank,
                sound,
                volume,
                pan,
                restarts,
            } => {
                let resources = self.game.resources().expect("loaded");
                let file = match bank {
                    SoundBank::Motif => resources.sounds.as_ref(),
                    SoundBank::Logo => resources.logo.as_ref().and_then(|logo| logo.sounds.as_ref()),
                    SoundBank::Storyboard => self.game.storyboard().and_then(|storyboard| storyboard.sounds.as_ref()),
                    // These come as `PlayFightSound`.
                    SoundBank::Fight | SoundBank::Common | SoundBank::Character(_) => None,
                };
                self.audio
                    .play_sound(context.audio, bank, file, sound, volume, pan, restarts)?;
            }
            GameEvent::PlayFightSound(request) => {
                let fight = self.game.fight();
                let file = fight.and_then(|fight| match request.bank {
                    SoundBank::Fight => fight.fight_sounds.as_ref(),
                    SoundBank::Common => fight.common_sounds.as_ref(),
                    SoundBank::Character(character) => fight.character_sounds[character].as_ref(),
                    SoundBank::Motif | SoundBank::Logo | SoundBank::Storyboard => None,
                });
                self.audio.play_fight_sound(context.audio, file, &request)?;
            }
            GameEvent::PlayMusic { music, volume } => {
                self.audio.play_music(context.assets, context.audio, &music, volume)?
            }
            GameEvent::StopMusic => self.audio.stop_music(context.audio),
            GameEvent::VolumesChanged(volumes) => self.audio.set_volumes(context.audio, volumes)?,
            GameEvent::LogoFinished => {
                self.presentation.release_logo(context.renderer)?;
                self.audio.release_bank(SoundBank::Logo);
            }
            GameEvent::StoryboardLoaded => {
                let resources = self.game.resources().expect("loaded");
                let storyboard = self.game.storyboard().expect("just loaded");
                let prepared = self
                    .presentation
                    .prepare_storyboard(context.renderer, resources, storyboard)?;
                self.defer_if_waiting(prepared, DeferredPreparation::Storyboard);
            }
            GameEvent::StoryboardReleased => {
                self.presentation.release_storyboard(context.renderer)?;
                self.audio.release_bank(SoundBank::Storyboard);
            }
            GameEvent::Warning(warning) => engine::log::warn!("{warning}"),
            GameEvent::HostNotSupported(why) => context.host_effects.push(HostEffect::ReportError(why)),
            GameEvent::PlayLog { number, text, finished } => {
                let now = context.time.unix_time().as_secs();
                self.play_logs.keep(context.storage, number, text, finished, now);
            }
            GameEvent::Portrait(change) => {
                match &change {
                    // Its search said so once, with where it looked.
                    PortraitChange::Unavailable {
                        reason: SpriteError::FileMissing,
                        ..
                    } => {}
                    PortraitChange::Unavailable {
                        character,
                        kind,
                        reason,
                    } => engine::log::warn!("character {}, {kind:?} portrait: {reason}", character.0),
                    _ => {}
                }
                let dropped = match &change {
                    PortraitChange::Dropped { character, .. } => Some(*character),
                    _ => None,
                };
                if let (Some(resources), Some(session)) = (self.game.resources(), self.game.session()) {
                    self.presentation
                        .portrait_change(context.renderer, resources, session, change)?;
                }
                if let Some(character) = dropped {
                    let held = self.presentation.large_portrait_places(character);
                    self.game.large_portraits_held(character, held);
                }
            }
            GameEvent::FightLoaded(sprites) => {
                let resources = self.game.resources().expect("loaded");
                let fight = self.game.fight().expect("just loaded");
                self.presentation
                    .prepare_fight(context.renderer, resources, fight, sprites)?;
                self.finish_online_fight(context.renderer)?;
            }
            GameEvent::StopFightSounds => self.audio.stop_fight_sounds(context.audio),
            GameEvent::StopFightSound(channel) => self.audio.stop_fight_channel(context.audio, channel),
            GameEvent::PanFightSound { player, channel, pan } => match channel {
                Some(number) => {
                    let channel = FightSoundChannel { player, number };
                    self.audio.pan_fight_channel(context.audio, channel, pan)?
                }
                None => self.audio.pan_fight_channels_of(context.audio, player, pan)?,
            },
            GameEvent::Rumble(rumble) => rumble_pads(context.input, &self.input, context.rumble, &rumble),
            GameEvent::ControlsChanged(controls) => self.input.bind(context.input_bindings, &controls)?,
            GameEvent::SavedSettingsWanted(key) => {
                let saved = read_saved_settings(context.storage, &key);
                // Loading ends a frame after mugen.cfg is read at the earliest, so this is empty;
                // were it later, the settings would apply now and the controls be bound again.
                for event in self.game.use_saved_settings(saved) {
                    self.handle(context, event)?;
                }
            }
            GameEvent::SaveSettings { key, text } => {
                let save = save_settings(context.storage, &key, &text);
                if save == SettingsSave::Refused {
                    // Load gives back what storage really holds, not what it refused.
                    self.game
                        .keep_saved_settings(read_saved_settings(context.storage, &key));
                }
                self.save_follower.follow(save);
            }
            GameEvent::ForgetSavedSettings(key) => forget_saved_settings(context.storage, &key),
            GameEvent::StopRumbles => context.rumble.stop_all(),
            GameEvent::FightCharactersArrived(sprites) => {
                // What the characters they take the place of sounded like goes with them.
                for character in sprites.iter().flat_map(|sprites| sprites.characters.iter()) {
                    self.audio.release_bank(SoundBank::Character(*character));
                }
                self.presentation
                    .fight_characters_arrived(context.renderer, self.game.fight(), sprites)?;
            }
            GameEvent::FightReleased => {
                self.presentation.release_fight(context.renderer)?;
                self.audio.release_fight_sounds(context.audio);
                context.rumble.stop_all();
            }
            GameEvent::PortraitsReleased => self.presentation.release_portraits(context.renderer)?,
            GameEvent::VersusSessionEnded => self.presentation.session_ended(context.renderer)?,
            GameEvent::OnlineOutOfSyncReport(report) => {
                engine::log::warn!("an online match went out of sync:\n{report}");
            }
            // No host keeps replays yet: storage holds text, and every value it keeps stays in
            // memory too.
            GameEvent::OnlineReplay(replay) => {
                engine::log::info!("an online match's replay of {} bytes isn't kept", replay.len());
            }
            GameEvent::Quit => context.host_effects.push(HostEffect::RequestQuit),
        }
        Ok(())
    }
}
