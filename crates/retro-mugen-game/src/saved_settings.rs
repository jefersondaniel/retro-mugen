//! The saved settings, from the game's side: they are read over `mugen.cfg`'s when loading ends,
//! and saved, loaded again or forgotten while the game runs. The host keeps the text; the game
//! only asks for it and hands it over, through [`GameEvent`]s.

use mugen_config::{Config, GameSettings};
use mugen_screens::SaveStatus;

use crate::{GameEvent, GameState, MotifResources, RetroMugenGame, Screen};

/// The settings `config` gives, with those `saved` gives over them. Saved text that can't be
/// read is left out, with a warning, and the file's settings are kept.
pub(crate) fn settings_with_saved(config: &Config, saved: Option<&str>, events: &mut Vec<GameEvent>) -> GameSettings {
    let from_file = GameSettings::from_config(config);
    let Some(text) = saved else {
        return from_file;
    };
    match from_file.read_saved(text) {
        Ok(settings) => settings,
        Err(error) => {
            events.push(GameEvent::Warning(format!("{error}: mugen.cfg's settings are used")));
            from_file
        }
    }
}

impl GameState {
    /// Asks the host to keep the settings as they are now, so the game starts with them from now
    /// on.
    pub fn save_settings(&self, resources: &MotifResources, events: &mut Vec<GameEvent>) {
        events.push(GameEvent::SaveSettings {
            key: resources.settings_key.clone(),
            text: self.settings.saved_text(),
        });
    }

    /// Takes the settings saved last, `saved`, over `mugen.cfg`'s, or `mugen.cfg`'s alone when
    /// nothing is saved; changes made since are lost. The host binds the controls again, applies
    /// the volumes, and stops what rumbles when they turn vibration off.
    pub fn load_settings(&mut self, resources: &MotifResources, saved: Option<&str>, events: &mut Vec<GameEvent>) {
        self.settings = settings_with_saved(&resources.config, saved, events);
        events.push(GameEvent::ControlsChanged(self.settings.controls));
        events.push(GameEvent::VolumesChanged(self.settings.volumes));
        self.stop_unwanted_rumbles(events);
    }

    /// Stops the pads' rumbles once Gamepad Vibration is off. While it is, the fights ask for none.
    pub(crate) fn stop_unwanted_rumbles(&self, events: &mut Vec<GameEvent>) {
        if !self.settings.gamepad_vibration {
            events.push(GameEvent::StopRumbles);
        }
    }

    /// Asks the host to let go of the saved settings, so the game starts with `mugen.cfg`'s from
    /// now on. The settings in use stay as they are.
    pub fn forget_saved_settings(&self, resources: &MotifResources, events: &mut Vec<GameEvent>) {
        events.push(GameEvent::ForgetSavedSettings(resources.settings_key.clone()));
    }

    /// How the last [`GameEvent::SaveSettings`] went: the options screen's box says so while
    /// it shows.
    pub fn save_status(&mut self, status: SaveStatus) {
        if let Screen::Options(state) = &mut self.screen {
            state.save_status(status);
        }
    }
}

impl RetroMugenGame {
    /// The host's answer to [`GameEvent::SaveSettings`], and to every change of it until storage
    /// has kept the text: the options screen's box says how the save went.
    pub fn save_status(&mut self, status: SaveStatus) {
        self.state.save_status(status);
    }
}
