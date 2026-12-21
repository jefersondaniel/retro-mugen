//! [`SelectCharacter`]: what the select and versus screens read from a
//! character's `.def` file.

use mugen_file_system::{parent_folder, ContentPath};
use mugen_sprites::PaletteId;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::local_size::read_local_size;

/// The first palette, from 0.
pub(crate) const FIRST_PALETTE: u8 = 0;
/// The group of an SFF v2 file's palettes a character can be picked in: item N is palette N.
const SELECTABLE_PALETTE_GROUP: i32 = 1;
/// A palette button pressed without and with Start.
pub(crate) const PALETTE_BUTTON_COUNT: usize = 12;
/// `[Palette Keymap]` keys, in the order of the buttons they stand for.
const PALETTE_KEYS: [&str; PALETTE_BUTTON_COUNT] = ["a", "b", "c", "x", "y", "z", "a2", "b2", "c2", "x2", "y2", "z2"];

/// One character of the grid.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelectCharacter {
    /// Its `.def` file, from the content folder.
    pub definition_path: String,
    /// `[Files] sprite`, as written.
    pub sprite_file: String,
    /// The name the screens show: `[Info] displayname` when the key is there, even blank, else
    /// `name`, without the quotes around it; what is between them is taken as written, as
    /// Ikemen-GO reads it.
    pub name: String,
    /// The width the character's portraits were made for, in pixels.
    pub local_width: u32,
    /// The palette each button chooses, from 0.
    pub palette_keymap: [u8; PALETTE_BUTTON_COUNT],
    /// Which palettes exist, one bit each: those `[Files] palN` names, and those its SFF v2
    /// sprite file lists ([`Self::add_listed_palettes`]).
    pub palettes: u32,
    /// `[Info] pal.defaults` as written, each palette from 0, in order, those among the twelve;
    /// the first palette when it names none. Those it has
    /// ([`Self::default_palettes_it_has`]) are the palettes the computer takes first, and those
    /// past the first six also join the palettes a taken one goes round
    /// ([`crate::PaletteReservations::reserve_for`]).
    pub default_palettes: Vec<u8>,
    /// `[Arcade] intro.storyboard`, as written: what plays before arcade mode's first match.
    pub intro_storyboard: Option<String>,
    /// `[Arcade] ending.storyboard`, as written: what plays when arcade mode is won.
    pub ending_storyboard: Option<String>,
}

impl SelectCharacter {
    /// Reads a character's `.def` in `language`: `[<language>.Info]` and the like replace the
    /// whole section where the file has them. `None` when it names no sprite file: it can't
    /// show or fight, so its cell stays empty.
    pub fn from_text(definition_path: &str, text: &TextFile, language: &str) -> Option<Self> {
        let files = text.localized_section("Files", language)?;
        let sprite_file = files.text("sprite")?.to_string();
        let info = text.localized_section_or_empty("Info", language);
        let name = info.raw("displayname").or_else(|| info.raw("name")).unwrap_or_default();
        let (palette_keymap, palettes) = read_palettes(text, files, language);
        let default_palettes = read_default_palettes(info);
        let arcade = text.localized_section_or_empty("Arcade", language);
        Some(Self {
            definition_path: definition_path.to_string(),
            sprite_file,
            name: name.to_string(),
            local_width: read_local_size(text, language).width,
            palette_keymap,
            palettes,
            default_palettes,
            intro_storyboard: arcade.text("intro.storyboard").map(str::to_string),
            ending_storyboard: arcade.text("ending.storyboard").map(str::to_string),
        })
    }

    /// Where a storyboard its `.def` names may be: in the character's folder, then where the
    /// motif's are looked for.
    pub fn storyboard_candidates(&self, written: &str, motif_candidates: Vec<String>) -> Vec<String> {
        let mut candidates = ContentPath::Folder {
            folder: parent_folder(&self.definition_path),
        }
        .candidates(written);
        for candidate in motif_candidates {
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
        candidates
    }

    /// Where its sprite file may be, in the order to try.
    pub fn sprite_candidates(&self) -> Vec<String> {
        ContentPath::Motif {
            motif_folder: parent_folder(&self.definition_path),
        }
        .candidates(&self.sprite_file)
    }

    /// Adds the palettes its sprite file lists: those of an SFF v2 file's group 1 numbered from
    /// 1 to 12 can be picked as those palettes, whether `[Files]` names them or not. An SFF v1
    /// file lists none. Follows Ikemen-GO.
    pub fn add_listed_palettes(&mut self, listed: impl IntoIterator<Item = PaletteId>) {
        for id in listed {
            let palette = Some(id)
                .filter(|id| id.group == SELECTABLE_PALETTE_GROUP)
                .and_then(|id| palette_from_number(id.item));
            if let Some(palette) = palette {
                self.palettes |= 1 << palette;
            }
        }
    }

    /// Whether it has `palette`, from 0.
    pub fn has_palette(&self, palette: u8) -> bool {
        u32::from(palette) < u32::BITS && self.palettes & (1 << palette) != 0
    }

    /// Its `pal.defaults` that it has, in order; the first palette when it has none of them, as
    /// in Ikemen-GO.
    pub fn default_palettes_it_has(&self) -> impl Iterator<Item = u8> + '_ {
        let has_one = self.default_palettes.iter().any(|&palette| self.has_palette(palette));
        self.default_palettes
            .iter()
            .copied()
            .filter(|&palette| self.has_palette(palette))
            .chain((!has_one).then_some(FIRST_PALETTE))
    }
}

/// The keymap and which palettes exist: `[Files] palN` says which, with a `[Palette Keymap]` or
/// without. Each button chooses its own number, but for a key the keymap lists, which chooses the
/// palette it names, from 1, as in Ikemen-GO. Our own rule for a number outside the twelve, which
/// no palette has: the first palette, the one Ikemen-GO's fight shows for a palette that doesn't
/// exist.
fn read_palettes(text: &TextFile, files: &TextSection, language: &str) -> ([u8; PALETTE_BUTTON_COUNT], u32) {
    let keymap_section = text.localized_section("Palette Keymap", language);
    let mut keymap = [0; PALETTE_BUTTON_COUNT];
    let mut palettes = 0;
    for (index, (slot, key)) in keymap.iter_mut().zip(PALETTE_KEYS).enumerate() {
        *slot = match keymap_section.and_then(|section| section.integer(key)) {
            Some(written) => palette_from_number(written).unwrap_or(FIRST_PALETTE),
            None => index as u8,
        };
        if files.text(&format!("pal{}", index + 1)).is_some() {
            palettes |= 1 << index;
        }
    }
    (keymap, palettes)
}

/// `[Info] pal.defaults`, each palette from 0, in order, those among the twelve; the first
/// palette when none is. Which of them the character has is known once its sprite file is read
/// too ([`SelectCharacter::default_palettes_it_has`]).
fn read_default_palettes(info: &TextSection) -> Vec<u8> {
    let mut defaults = Vec::new();
    if let Some(list) = info.list("pal.defaults") {
        for index in 0..list.len() {
            if let Some(palette) = list.integer(index).and_then(palette_from_number) {
                defaults.push(palette);
            }
        }
    }
    if defaults.is_empty() {
        defaults.push(FIRST_PALETTE);
    }
    defaults
}

/// The palette a number written from 1 names, from 0, when it is one of the twelve.
fn palette_from_number(written: i32) -> Option<u8> {
    let palette = written.checked_sub(1)?;
    u8::try_from(palette)
        .ok()
        .filter(|&palette| usize::from(palette) < PALETTE_BUTTON_COUNT)
}
