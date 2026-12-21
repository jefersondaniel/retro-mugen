//! [`Volumes`]: the `[Sound]` volumes of `mugen.cfg`, in percent.

use mugen_text::{TextSection, ValueSource};

/// A volume that leaves the sound as loud as it was recorded, the loudest one.
const FULL_VOLUME_PERCENT: u8 = 100;
/// The quietest volume: silence.
const SILENT_PERCENT: u8 = 0;
/// Volumes are written in percent (0 to 100).
const PERCENT: f32 = 100.0;
/// `[Sound] Sound`'s value that turns sound off. Any other number turns it on.
const SOUND_OFF: i32 = 0;

/// Each volume when `[Sound]` doesn't give it, or gives no number: the stock `mugen.cfg`'s,
/// which Ikemen-GO's default configuration gives too.
const DEFAULT_MASTER_PERCENT: u8 = 100;
const DEFAULT_SOUND_PERCENT: u8 = 80;
const DEFAULT_MUSIC_PERCENT: u8 = 75;

/// Volumes in percent (0 to 100).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Volumes {
    pub enabled: bool,
    pub master: u8,
    pub sound: u8,
    pub music: u8,
}

impl Volumes {
    /// The volumes of a `[Sound]` that writes none: sound on, the master volume at 100, sound
    /// effects at 80 and music at 75, as the stock `mugen.cfg` writes them.
    pub const UNWRITTEN: Volumes = Volumes {
        enabled: true,
        master: DEFAULT_MASTER_PERCENT,
        sound: DEFAULT_SOUND_PERCENT,
        music: DEFAULT_MUSIC_PERCENT,
    };

    /// Reads `Sound`, `MasterVolume`, `WavVolume` and `BGMVolume`.
    pub fn from_section(sound: &TextSection) -> Self {
        Self::UNWRITTEN.read_over(sound)
    }

    /// The volumes `sound` writes, with those it doesn't write, or writes without a number, kept
    /// from these. `Sound` is a switch read the same way: `Sound =` keeps it as it was. Follows
    /// Ikemen-GO, which keeps a switch written empty.
    pub fn read_over(&self, sound: &TextSection) -> Self {
        Self {
            enabled: sound
                .integer("Sound")
                .map_or(self.enabled, |switch| switch != SOUND_OFF),
            master: read_percent(sound, "MasterVolume", self.master),
            sound: read_percent(sound, "WavVolume", self.sound),
            music: read_percent(sound, "BGMVolume", self.music),
        }
    }

    /// The gain of sound effects, from 0.0 to 1.0.
    pub fn sound_gain(&self) -> f32 {
        self.gain(self.sound)
    }

    /// The gain of music, from 0.0 to 1.0.
    pub fn music_gain(&self) -> f32 {
        self.gain(self.music)
    }

    /// The master volume applied to one of the other volumes.
    fn gain(&self, volume: u8) -> f32 {
        if self.enabled {
            self.master as f32 / PERCENT * volume as f32 / PERCENT
        } else {
            0.0
        }
    }
}

/// A volume. One that holds no number (`MasterVolume =`) is `unwritten`, not 0. One written
/// with a fraction is its whole number, as every number of `mugen.cfg` is read (`50.5` is 50).
fn read_percent(sound: &TextSection, key: &str, unwritten: u8) -> u8 {
    sound.integer(key).map_or(unwritten, written_percent)
}

/// A written volume as kept: held within 0 to 100, the range the stock `mugen.cfg` gives each
/// volume, so 150 plays at 100 and -5 is silent. Our own rule: Ikemen-GO keeps such a value as
/// written and only keeps the final loudness of a sound from going under silence or over twice
/// its recorded one; nothing public says a volume over 100 makes a sound louder than recorded.
fn written_percent(percent: i32) -> u8 {
    percent.clamp(SILENT_PERCENT.into(), FULL_VOLUME_PERCENT.into()) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_text::TextFile;

    fn read_over(volumes: Volumes, text: &str) -> Volumes {
        volumes.read_over(TextFile::parse(text).section_or_empty("Sound"))
    }

    #[test]
    fn volumes_are_held_within_0_and_100() {
        let read = |value: &str| {
            let volumes = read_over(
                Volumes::UNWRITTEN,
                &format!("[Sound]\nMasterVolume = {value}\nWavVolume = {value}\nBGMVolume = {value}\n"),
            );
            [volumes.master, volumes.sound, volumes.music]
        };
        assert_eq!(read("150"), [100; 3]);
        assert_eq!(read("-5"), [0; 3]);
        assert_eq!(read("50.5"), [50; 3], "a fraction is cut");
        let loud = read_over(
            Volumes::UNWRITTEN,
            "[Sound]\nMasterVolume = 150\nWavVolume = 150\nBGMVolume = 150\n",
        );
        assert_eq!(
            (loud.sound_gain(), loud.music_gain()),
            (1.0, 1.0),
            "never louder than recorded"
        );
        let quiet = read_over(
            Volumes::UNWRITTEN,
            "[Sound]\nMasterVolume = 50\nWavVolume = -5\nBGMVolume = 50.5\n",
        );
        assert_eq!((quiet.sound_gain(), quiet.music_gain()), (0.0, 0.25));
    }

    #[test]
    fn unwritten_volumes_are_the_stock_files() {
        assert_eq!(read_over(Volumes::UNWRITTEN, "[Sound]\n"), Volumes::UNWRITTEN);
        let unwritten = Volumes::from_section(TextFile::parse("").section_or_empty("Sound"));
        assert_eq!((unwritten.master, unwritten.sound, unwritten.music), (100, 80, 75));
        assert!(unwritten.enabled);
        let blank = read_over(
            Volumes::UNWRITTEN,
            "[Sound]\nMasterVolume =\nWavVolume = loud\nBGMVolume = \n",
        );
        assert_eq!(blank, Volumes::UNWRITTEN, "blank or with no number, as unwritten");
    }

    #[test]
    fn a_blank_or_unreadable_sound_switch_keeps_the_earlier_one() {
        let muted = Volumes {
            enabled: false,
            ..Volumes::UNWRITTEN
        };
        assert!(
            read_over(Volumes::UNWRITTEN, "[Sound]\nSound =\n").enabled,
            "blank keeps it on"
        );
        assert!(!read_over(muted, "[Sound]\nSound =\n").enabled, "and off");
        assert!(read_over(Volumes::UNWRITTEN, "[Sound]\nSound = yes\n").enabled);
        assert!(!read_over(Volumes::UNWRITTEN, "[Sound]\nSound = 0\n").enabled);
        assert!(
            read_over(muted, "[Sound]\nSound = 2\n").enabled,
            "any other number is on"
        );
    }
}
