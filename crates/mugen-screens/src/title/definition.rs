//! [`TitleScreenDefinition`]: the `[Title Info]` section of a motif.

use mugen_elements::ElementDefinition;
use mugen_sounds::SoundId;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::local_size::read_local_size;
use crate::{InformationBoxDefinition, MenuDefinition};

/// `fadein.time` and `fadeout.time` when missing. Follows Ikemen-GO's default, the stock motif's
/// value. One of 0 is no fade.
const DEFAULT_FADE_TIME: u32 = 10;

/// `[Title Info]`.
#[derive(Clone, PartialEq, Debug)]
pub struct TitleScreenDefinition {
    pub fade_in_time: u32,
    pub fade_out_time: u32,
    pub menu: MenuDefinition,
    pub cursor_move_sound: Option<SoundId>,
    pub cursor_done_sound: Option<SoundId>,
    /// `cancel.snd`: what Esc, or a pad's East, closing the information box plays. Follows
    /// Ikemen-GO, whose box closes with a cancel sound, by default this one; its menu key, which
    /// also plays it, has no counterpart here.
    pub cancel_sound: Option<SoundId>,
    /// Shown between the title and the select screen, while `select.def` and the
    /// `.def` files it names load. Nothing when the motif gives none.
    pub loading_wait: ElementDefinition,
    /// `[Infobox]` and `[Infobox Text]`: what the box F1 opens says.
    pub information_box: InformationBoxDefinition,
}

impl TitleScreenDefinition {
    /// Reads `[Title Info]`, or `[<language>.Title Info]` when it exists.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Title Info", language);
        Self {
            fade_in_time: section.get_or("fadein.time", DEFAULT_FADE_TIME),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_TIME),
            menu: MenuDefinition::from_section(section, read_local_size(text, language)),
            cursor_move_sound: read_sound(section, "cursor.move.snd"),
            cursor_done_sound: read_sound(section, "cursor.done.snd"),
            cancel_sound: read_sound(section, "cancel.snd"),
            loading_wait: ElementDefinition::from_section(section, "loading.wait"),
            information_box: InformationBoxDefinition::from_text(text, language),
        }
    }
}

/// `group, number`. A negative group means no sound. A missing key gives
/// [`missing_title_sound`].
fn read_sound(section: &TextSection, key: &str) -> Option<SoundId> {
    match section.get::<SoundId>(key) {
        Some(sound) => Some(sound).filter(|sound| sound.group >= 0),
        None => missing_title_sound(key),
    }
}

/// `cursor.move.snd` when missing. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_CURSOR_MOVE_SOUND: SoundId = SoundId::new(100, 0);
/// `cursor.done.snd` when missing. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_CURSOR_DONE_SOUND: SoundId = SoundId::new(100, 1);
/// `cancel.snd` when missing. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_CANCEL_SOUND: SoundId = SoundId::new(100, 2);

/// The sound of `cursor.move.snd`, `cursor.done.snd` or `cancel.snd` when `[Title Info]`
/// doesn't write it, or writes no number: the motif's sound of Ikemen-GO's default.
fn missing_title_sound(key: &str) -> Option<SoundId> {
    match key {
        "cursor.move.snd" => Some(DEFAULT_CURSOR_MOVE_SOUND),
        "cursor.done.snd" => Some(DEFAULT_CURSOR_DONE_SOUND),
        "cancel.snd" => Some(DEFAULT_CANCEL_SOUND),
        _ => None,
    }
}
