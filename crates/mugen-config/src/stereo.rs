//! [`Stereo`]: how `[Sound]` of `mugen.cfg` places sounds between the speakers.

use mugen_text::{TextSection, ValueSource};

/// `PanningWidth` when `mugen.cfg` doesn't write it: 240, what every stock `mugen.cfg` writes,
/// so a file without the key sounds as the stock one does. Our own rule: Ikemen-GO pans by
/// another key.
const DEFAULT_PANNING_WIDTH: i32 = 240;
/// What `StereoEffects` and `ReverseStereo` read as off. Any other integer is on.
const OFF: i32 = 0;

/// `StereoEffects`, which the saved settings write under the same name.
pub(crate) const EFFECTS_KEY: &str = "StereoEffects";

/// The switch `key` of a `[Sound]`, or `unwritten` when it gives no number.
fn read_switch(sound: &TextSection, key: &str, unwritten: bool) -> bool {
    sound.integer(key).map_or(unwritten, |value| value != OFF)
}

/// How sounds are panned. The options screen changes `StereoEffects` alone
/// ([`GameSettings::stereo`](crate::GameSettings::stereo)). These keys only say how far a
/// sound pans for where it sounds from; where that is while a sound plays is the fight's rule
/// (`mugen-fight`'s fight sounds): a sound from a player follows it, and is panned again as it
/// moves, and `SndPan` moves one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stereo {
    /// `StereoEffects`: whether a fight's sounds pan to where they come from. Off, every sound
    /// plays in the middle, even one `SndPan` moves or a storyboard pans. Follows Ikemen-GO, and
    /// the stock file, which names no exception.
    pub effects: bool,
    /// `PanningWidth`: how wide the field a fight's sounds pan across is. The wider, the nearer
    /// the middle a sound sounds; 0 or less pans nothing.
    pub panning_width: i32,
    /// `ReverseStereo`: the left and right speakers swapped, for every sound that pans.
    pub reversed: bool,
}

impl Stereo {
    /// The stereo of a `[Sound]` that writes none: effects on, not reversed.
    pub const UNWRITTEN: Stereo = Stereo {
        effects: true,
        panning_width: DEFAULT_PANNING_WIDTH,
        reversed: false,
    };

    /// Reads `StereoEffects`, `PanningWidth` and `ReverseStereo` as integers. A key that is
    /// missing, blank or holds no number keeps [`Stereo::UNWRITTEN`]'s, as the volumes beside
    /// them do.
    pub fn from_section(sound: &TextSection) -> Self {
        let unwritten = Self::UNWRITTEN;
        Self {
            effects: Self::read_effects(sound, unwritten.effects),
            panning_width: sound.integer("PanningWidth").unwrap_or(unwritten.panning_width),
            reversed: read_switch(sound, "ReverseStereo", unwritten.reversed),
        }
    }

    /// `StereoEffects` of a `[Sound]`, or `unwritten` when it gives none.
    pub(crate) fn read_effects(sound: &TextSection, unwritten: bool) -> bool {
        read_switch(sound, EFFECTS_KEY, unwritten)
    }

    /// A pan from -1.0 (left) to 1.0 (right) as the speakers hear it.
    pub fn heard_pan(&self, pan: f32) -> f32 {
        if self.reversed {
            -pan
        } else {
            pan
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_text::TextFile;

    fn stereo(text: &str) -> Stereo {
        let file = TextFile::parse(text);
        Stereo::from_section(file.section_or_empty("Sound"))
    }

    #[test]
    fn reads_the_stereo_keys_with_their_defaults() {
        let unwritten = stereo("");
        assert_eq!(unwritten, Stereo::UNWRITTEN);
        assert!(unwritten.effects);
        assert_eq!(unwritten.panning_width, 240, "the stock file's");
        assert!(!unwritten.reversed);
        let written = stereo("[Sound]\nStereoEffects = 0\nPanningWidth = 320\nReverseStereo = 1\n");
        assert_eq!(
            written,
            Stereo {
                effects: false,
                panning_width: 320,
                reversed: true,
            }
        );
        assert_eq!(
            stereo("[Sound]\nStereoEffects =\nPanningWidth =\nReverseStereo =\n"),
            Stereo::UNWRITTEN,
            "blank keeps the defaults"
        );
        assert_eq!(
            stereo("[Sound]\nStereoEffects = yes\nPanningWidth = wide\nReverseStereo = no\n"),
            Stereo::UNWRITTEN,
            "so does a value with no number"
        );
        assert_eq!(stereo("[Sound]\nPanningWidth = 100px\n").panning_width, 100);
        assert_eq!(
            stereo("[Sound]\nPanningWidth = 0\n").panning_width,
            0,
            "kept as written"
        );
    }

    #[test]
    fn reversed_stereo_swaps_the_sides() {
        assert_eq!(Stereo::UNWRITTEN.heard_pan(0.5), 0.5);
        let reversed = Stereo {
            reversed: true,
            ..Stereo::UNWRITTEN
        };
        assert_eq!(reversed.heard_pan(0.5), -0.5);
        assert_eq!(reversed.heard_pan(-1.0), 1.0);
    }
}
