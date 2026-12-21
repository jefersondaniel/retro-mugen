//! [`CharacterPalettes`]: which palette a sprite shows with, given the one chosen and its
//! player's `RemapPal`s.
//!
//! An SFF v2 sprite says which palette it is on. An SFF v1 sprite doesn't, so the
//! file's palettes are numbered from `.act` files.
//!
//! In a fight, the palette a player chose reaches an SFF v2 character's sprites only through
//! `RemapPal`, as the stock state 5900 draws 1,1 in it as a round starts: a character whose
//! states don't shows 1,1. In an SFF v1 file the choice is put in place as a round starts, for
//! every sprite that shares its palette with the standing frame or the small portrait, once at
//! least one `.act` file was read, and a `RemapPal` then draws a palette in another on top of
//! it. Follows Ikemen-GO. A portrait shows the choice directly, whatever the version.

use std::sync::Arc;

use mugen_sprites::{ListedPalette, Palette, PaletteId, PaletteSource, SpriteId};

use crate::PALETTE_COUNT;

/// The group of the palettes that can be chosen.
const CHOOSABLE_GROUP: i32 = 1;

/// The colours of an `.act` file.
const ACT_COLOR_COUNT: usize = Palette::COLOR_COUNT;

/// The colours of an SFF v1 sprite's palette.
const BLOCK_COLOR_COUNT: usize = Palette::COLOR_COUNT;

/// The standing frame.
const STANDING_SPRITE: SpriteId = SpriteId::new(0, 0);

/// The small portrait.
const SMALL_PORTRAIT_SPRITE: SpriteId = SpriteId::new(9000, 0);

/// The sprites whose palettes [`CharacterPalettes::new`] is given, in an SFF v1 file: the
/// standing frame and the small portrait. A sprite that shares its palette with either is on
/// the selectable palette. Follows Ikemen-GO.
pub const FIRST_PALETTE_SPRITES: [SpriteId; 2] = [STANDING_SPRITE, SMALL_PORTRAIT_SPRITE];

/// The id an SFF v1 sprite with a palette of its own goes by for a remap. A remap's source group
/// of -1 stands for every palette, so no remap names this one as its source: only one that
/// draws every palette in another reaches such a sprite. Follows Ikemen-GO, where these palettes
/// have no id a `RemapPal` can name, and a source of -1 draws every palette of as many colours
/// as its destination.
const OWN_BLOCK_PALETTE: PaletteId = PaletteId::new(-1, -1);

/// A palette that can be chosen, by its place from 0, which is 1,1.
#[derive(Clone, PartialEq, Debug)]
pub struct ChosenPalette {
    pub palette: Arc<Palette>,
    pub color_count: usize,
}

impl ChosenPalette {
    /// The id it goes by in an SFF v2 file's list.
    pub fn id(index: usize) -> PaletteId {
        PaletteId::new(CHOOSABLE_GROUP, index as i32 + 1)
    }

    /// From an SFF v2 file's list.
    pub fn listed(listed: ListedPalette) -> Self {
        Self {
            palette: listed.palette,
            color_count: listed.color_count,
        }
    }

    /// From an `.act` file.
    pub fn from_act(palette: Palette) -> Self {
        Self {
            palette: Arc::new(palette),
            color_count: ACT_COLOR_COUNT,
        }
    }
}

/// The palette a sprite is on, as a remap names it, and how many colours it has, which the
/// palette a remap draws it in must have too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RemapSource {
    pub id: PaletteId,
    pub color_count: usize,
}

/// A palette an SFF v2 file lists besides those that can be chosen, by its id.
#[derive(Clone, PartialEq, Debug)]
struct ListedOther {
    id: PaletteId,
    palette: ChosenPalette,
}

/// The palettes read for a character.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CharacterPalettes {
    palettes: [Option<ChosenPalette>; PALETTE_COUNT],
    /// Every other palette its SFF v2 file lists, which a remap may draw a sprite in, in the
    /// order of their ids, group first, so that one is found without going through them all.
    others: Vec<ListedOther>,
    /// The palettes of [`FIRST_PALETTE_SPRITES`], in an SFF v1 file.
    first_palette_sources: [Option<PaletteSource>; FIRST_PALETTE_SPRITES.len()],
}

impl CharacterPalettes {
    pub fn new(first_palette_sources: [PaletteSource; FIRST_PALETTE_SPRITES.len()]) -> Self {
        Self {
            palettes: Default::default(),
            others: Vec::new(),
            first_palette_sources: first_palette_sources.map(|source| match source {
                PaletteSource::Block { .. } => Some(source),
                PaletteSource::Listed { .. } | PaletteSource::Unknown => None,
            }),
        }
    }

    /// Adds the palette at `index`, from 0. One outside the twelve is dropped.
    pub fn add(&mut self, index: usize, palette: ChosenPalette) {
        if let Some(slot) = self.palettes.get_mut(index) {
            *slot = Some(palette);
        }
    }

    /// Adds a palette its SFF v2 file lists as `id`, for a remap to draw sprites in. One of the
    /// twelve that can be chosen is added in its place, as [`add`](Self::add) adds it; of two
    /// others with the same id, the first stays, as the file is read.
    pub fn add_listed(&mut self, id: PaletteId, palette: ChosenPalette) {
        if let Some(index) = choosable_index(id) {
            self.add(index, palette);
            return;
        }
        if let Err(place) = self.other_place(id) {
            self.others.insert(place, ListedOther { id, palette });
        }
    }

    /// The palette at `index`, from 0, when it was read.
    pub fn get(&self, index: usize) -> Option<&ChosenPalette> {
        self.palettes.get(index)?.as_ref()
    }

    /// What a fight's sprite on `source`, whose own palette is `own`, shows with when the
    /// palette at `chosen`, from 0, was chosen and no remap changes it: what
    /// [`drawn_in`](Self::drawn_in) says with no remap, else `own`.
    pub fn shown(&self, chosen: usize, source: PaletteSource, own: &Arc<Palette>) -> Arc<Palette> {
        Arc::clone(self.drawn_in(chosen, source, |_| None).unwrap_or(own))
    }

    /// The palette of the table a fight's sprite on `source` is drawn in, the palette at
    /// `chosen`, from 0, having been chosen, and `remapped_to` giving the palette a remap draws
    /// each palette in, as its player's `RemapPal`s say, or `None` when no remap names it. `None`
    /// when it is drawn in its own.
    ///
    /// A sprite a remap names is drawn in the palette it is remapped to, when the character has
    /// it with as many colours, even one remapped to its own id: an SFF v1 sprite on the
    /// selectable palette that a remap of every palette, or an `ownpal` item's `remappal`, draws
    /// in 1,1 shows 1,1, not the one chosen. Otherwise, and with no remap, as the round put it:
    /// an SFF v1 sprite as [`chosen_for`](Self::chosen_for) says, and an SFF v2 one in the
    /// table's palette of its own id, which an `.act` file may have replaced. Follows Ikemen-GO.
    ///
    /// A `RemapPal` of 1,1 to itself removes the remap of 1,1, as the docs say, and leaves an SFF
    /// v1 sprite in the one chosen as the round started. Ikemen-GO puts that choice in place as a
    /// remap, which this removes too, so there it shows 1,1. Here the choice is put in place
    /// outside `RemapPal`: the documentation's history tells of a hardcoded palette change for SFF
    /// v1 sprites, made for characters that override state 5900, and says nothing of a remap of
    /// 1,1 to itself.
    pub fn drawn_in(
        &self,
        chosen: usize,
        source: PaletteSource,
        remapped_to: impl Fn(PaletteId) -> Option<PaletteId>,
    ) -> Option<&Arc<Palette>> {
        let unremapped = match source {
            PaletteSource::Listed { id, .. } => self.held(id).map(|palette| &palette.palette),
            PaletteSource::Block { .. } | PaletteSource::Unknown => self.chosen_for(chosen, source),
        };
        let Some(remap_source) = self.remap_source(source) else {
            return unremapped;
        };
        let Some(destination) = remapped_to(remap_source.id) else {
            return unremapped;
        };
        // A palette the character lacks leaves it as it was.
        self.remapped(remap_source, destination).or(unremapped)
    }

    /// The palette of the table a fight's sprite on `source` is drawn in when `chosen` is, as a
    /// round starts, before any remap. `None` when it is drawn in its own.
    ///
    /// The choice reaches an SFF v1 file's sprites on the selectable palette, those
    /// [`FIRST_PALETTE_SPRITES`] share theirs with, whatever the character's states do. Follows
    /// Ikemen-GO, which puts the choice in place for SFF v1 as a round starts, and for SFF v2
    /// only through the `RemapPal` of state 5900: an SFF v2 sprite gets `None`.
    ///
    /// A palette chosen that wasn't read gives way to the first that was. Follows Ikemen-GO.
    pub fn chosen_for(&self, chosen: usize, source: PaletteSource) -> Option<&Arc<Palette>> {
        let shown = match source {
            PaletteSource::Block { .. } if self.is_on_first_palette(source) => self.chosen_or_first(chosen),
            PaletteSource::Block { .. } | PaletteSource::Listed { .. } | PaletteSource::Unknown => None,
        };
        shown.map(|palette| &palette.palette)
    }

    /// The palette of the table a portrait on `source` shows in when `chosen` is: the chosen one
    /// for a sprite on the selectable palette, of an SFF v1 file as
    /// [`chosen_for`](Self::chosen_for) says, and of an SFF v2 file listed on 1,1, when the
    /// palette chosen has as many colours as 1,1. `None` when it shows in its own. Follows
    /// Ikemen-GO, which gives portraits the choice directly, without `RemapPal`.
    pub fn chosen_for_portrait(&self, chosen: usize, source: PaletteSource) -> Option<&Arc<Palette>> {
        match source {
            PaletteSource::Listed { id, color_count } if id == ChosenPalette::id(0) => {
                let first_count = self.color_count_of(id, color_count);
                self.chosen_or_first(chosen)
                    .filter(|palette| palette.color_count == first_count)
                    .map(|palette| &palette.palette)
            }
            PaletteSource::Block { .. } | PaletteSource::Listed { .. } | PaletteSource::Unknown => {
                self.chosen_for(chosen, source)
            }
        }
    }

    /// The palette a remap names for a sprite on `source`: the id `RemapPal` reads it by, and
    /// its colours, those of the table's palette when it holds it, which an `.act` file may have
    /// given. An SFF v1 sprite on the selectable palette goes by 1,1, and one with a palette of
    /// its own by an id only a remap of every palette reaches. Follows Ikemen-GO. `None` when
    /// the file doesn't say.
    pub fn remap_source(&self, source: PaletteSource) -> Option<RemapSource> {
        match source {
            PaletteSource::Listed { id, color_count } => Some(RemapSource {
                id,
                color_count: self.color_count_of(id, color_count),
            }),
            PaletteSource::Block { .. } => Some(RemapSource {
                id: if self.is_on_first_palette(source) {
                    ChosenPalette::id(0)
                } else {
                    OWN_BLOCK_PALETTE
                },
                color_count: BLOCK_COLOR_COUNT,
            }),
            PaletteSource::Unknown => None,
        }
    }

    /// The palette a sprite on `source` is drawn in when a remap draws `source` as
    /// `destination`, when it was read and has as many colours. Otherwise the sprite keeps its own.
    pub fn remapped(&self, source: RemapSource, destination: PaletteId) -> Option<&Arc<Palette>> {
        self.remap_destination(destination)
            .filter(|palette| palette.color_count == source.color_count)
            .map(|palette| &palette.palette)
    }

    /// The palette `destination` names, among those a remap may draw a sprite in: any the
    /// character has, by its id. Follows Ikemen-GO. The palettes it has are those
    /// [`add`](Self::add) and [`add_listed`](Self::add_listed) were given: 1,1 to 1,12, and every
    /// other its SFF v2 file lists.
    fn remap_destination(&self, destination: PaletteId) -> Option<&ChosenPalette> {
        self.held(destination)
    }

    /// The palette the table holds as `id`.
    fn held(&self, id: PaletteId) -> Option<&ChosenPalette> {
        match choosable_index(id) {
            Some(index) => self.get(index),
            None => self.other_place(id).ok().map(|place| &self.others[place].palette),
        }
    }

    /// Where among [`others`](Self::others) the palette `id` is, or would go.
    fn other_place(&self, id: PaletteId) -> Result<usize, usize> {
        self.others
            .binary_search_by(|other| other.id.group.cmp(&id.group).then(other.id.item.cmp(&id.item)))
    }

    /// How many colours the palette `id` has, for a sprite listed on it with `listed_count`: the
    /// table's palette's when it holds `id`, else the file's.
    fn color_count_of(&self, id: PaletteId, listed_count: usize) -> usize {
        self.held(id).map_or(listed_count, |palette| palette.color_count)
    }

    /// The palette at `chosen`, else the first that was read.
    fn chosen_or_first(&self, chosen: usize) -> Option<&ChosenPalette> {
        self.get(chosen).or_else(|| self.palettes.iter().flatten().next())
    }

    /// Whether an SFF v1 sprite on `source` counts as being on the selectable palette: it shares
    /// its palette with one of [`FIRST_PALETTE_SPRITES`], and the character has at least one
    /// `.act` file, the first palette's or another. Follows Ikemen-GO.
    fn is_on_first_palette(&self, source: PaletteSource) -> bool {
        matches!(source, PaletteSource::Block { .. })
            && self.palettes.iter().any(Option::is_some)
            && self.first_palette_sources.contains(&Some(source))
    }
}

/// The place, from 0, of the palette `id` among those that can be chosen, 1,1 to 1,12. `None`
/// for any other.
fn choosable_index(id: PaletteId) -> Option<usize> {
    if id.group != CHOOSABLE_GROUP {
        return None;
    }
    let index = usize::try_from(id.item).ok()?.checked_sub(1)?;
    (index < PALETTE_COUNT).then_some(index)
}

#[cfg(test)]
mod tests {
    use mugen_sprites::Color;

    use super::*;

    fn palette(red: u8) -> Palette {
        Palette::new([Color::new(red, 0, 0); Palette::COLOR_COUNT])
    }

    fn listed(red: u8, color_count: usize) -> ChosenPalette {
        ChosenPalette {
            palette: Arc::new(palette(red)),
            color_count,
        }
    }

    const FIRST: PaletteId = PaletteId::new(1, 1);

    fn red(palette: &Palette) -> u8 {
        palette.color(1).red
    }

    /// An SFF v2 sprite listed on 1,`item` with `color_count` colours.
    fn listed_on(item: i32, color_count: usize) -> PaletteSource {
        PaletteSource::Listed {
            id: PaletteId::new(CHOOSABLE_GROUP, item),
            color_count,
        }
    }

    /// SFF v1 sprites: one sharing the standing frame's palette, one the small portrait's, and
    /// one with a palette of its own.
    const STANDING: PaletteSource = PaletteSource::Block { start: 10 };
    const PORTRAIT: PaletteSource = PaletteSource::Block { start: 20 };
    const OWN_BLOCK: PaletteSource = PaletteSource::Block { start: 30 };

    /// An SFF v1 character whose standing frame and small portrait are on `sources`, with the
    /// `.act` files at `read`, from 0, whose first colour's red is their place from 1.
    fn block_character(sources: [PaletteSource; FIRST_PALETTE_SPRITES.len()], read: &[usize]) -> CharacterPalettes {
        let mut palettes = CharacterPalettes::new(sources);
        for &index in read {
            palettes.add(index, ChosenPalette::from_act(palette(index as u8 + 1)));
        }
        palettes
    }

    /// An SFF v2 character with the palettes of `read`, by their place from 0 and colours, whose
    /// first colour's red is their place from 1.
    fn listed_character(read: &[(usize, usize)]) -> CharacterPalettes {
        let mut palettes = CharacterPalettes::default();
        for &(index, color_count) in read {
            palettes.add(index, listed(index as u8 + 1, color_count));
        }
        palettes
    }

    fn own() -> Arc<Palette> {
        Arc::new(palette(99))
    }

    /// The remaps a player whose state 5900 draws 1,1 in the palette at `chosen`, from 0, has.
    fn remapped_to_chosen(chosen: usize) -> impl Fn(PaletteId) -> Option<PaletteId> {
        move |palette| (palette == FIRST).then_some(ChosenPalette::id(chosen))
    }

    /// No remap at all.
    fn unremapped(_: PaletteId) -> Option<PaletteId> {
        None
    }

    #[test]
    fn the_choice_reaches_a_listed_sprite_only_through_a_remap() {
        let palettes = listed_character(&[(0, 256), (2, 256)]);
        assert!(
            palettes.chosen_for(2, listed_on(1, 256)).is_none(),
            "nothing as the round starts"
        );
        assert_eq!(
            red(palettes.drawn_in(2, listed_on(1, 256), remapped_to_chosen(2)).unwrap()),
            3,
            "state 5900's RemapPal of 1,1 to 1,3"
        );
        assert_eq!(
            red(palettes.drawn_in(2, listed_on(1, 256), unremapped).unwrap()),
            1,
            "a character whose state 5900 has no RemapPal shows 1,1"
        );
        assert_eq!(
            red(&palettes.shown(2, listed_on(1, 256), &own())),
            1,
            "with no RemapPal"
        );
        assert_eq!(
            red(palettes.drawn_in(5, listed_on(1, 256), remapped_to_chosen(5)).unwrap()),
            1,
            "1,6 wasn't read: it stays in 1,1"
        );
    }

    #[test]
    fn a_portrait_on_the_first_palette_shows_the_chosen_one() {
        let palettes = listed_character(&[(0, 256), (2, 256)]);
        assert_eq!(red(palettes.chosen_for_portrait(2, listed_on(1, 256)).unwrap()), 3);
        assert_eq!(red(palettes.chosen_for_portrait(0, listed_on(1, 256)).unwrap()), 1);
        assert_eq!(
            red(palettes.chosen_for_portrait(5, listed_on(1, 256)).unwrap()),
            1,
            "1,6 wasn't read: the first that was"
        );
        let blocks = block_character([STANDING, PORTRAIT], &[0, 1]);
        assert_eq!(red(blocks.chosen_for_portrait(1, PORTRAIT).unwrap()), 2);
    }

    #[test]
    fn a_listed_sprite_keeps_its_own_when_it_cant_change() {
        let palettes = listed_character(&[(0, 32), (2, 256)]);
        assert_eq!(
            red(palettes.drawn_in(2, listed_on(1, 32), remapped_to_chosen(2)).unwrap()),
            1,
            "1,3 has more colours: it stays in 1,1"
        );
        assert!(
            palettes.chosen_for_portrait(2, listed_on(1, 32)).is_none(),
            "nor does its portrait change"
        );
        assert_eq!(
            red(palettes.drawn_in(2, listed_on(3, 256), remapped_to_chosen(2)).unwrap()),
            3,
            "it isn't on 1,1: in the table's 1,3, its own"
        );
        let second_group = PaletteSource::Listed {
            id: PaletteId::new(2, 1),
            color_count: 256,
        };
        assert_eq!(red(&palettes.shown(2, second_group, &own())), 99, "2,1 wasn't read");
        assert_eq!(red(&palettes.shown(2, PaletteSource::Unknown, &own())), 99);
        assert!(CharacterPalettes::default()
            .drawn_in(0, listed_on(1, 256), unremapped)
            .is_none());
    }

    #[test]
    fn a_remap_may_draw_in_any_palette_the_file_lists() {
        let mut palettes = CharacterPalettes::default();
        palettes.add_listed(FIRST, listed(1, 256));
        palettes.add_listed(PaletteId::new(2, 1), listed(21, 256));
        palettes.add_listed(PaletteId::new(1, 13), listed(13, 256));
        palettes.add_listed(PaletteId::new(2, 1), listed(77, 256));
        let source = palettes.remap_source(listed_on(1, 256)).unwrap();
        for (destination, expected) in [(FIRST, 1), (PaletteId::new(1, 13), 13), (PaletteId::new(2, 1), 21)] {
            let remapped = palettes.remapped(source, destination);
            assert_eq!(remapped.map(|palette| red(palette)), Some(expected), "{destination:?}");
        }
        assert!(palettes.remapped(source, PaletteId::new(3, 1)).is_none(), "not listed");
        let on_second_group = PaletteSource::Listed {
            id: PaletteId::new(2, 1),
            color_count: 256,
        };
        assert_eq!(
            red(palettes.drawn_in(0, on_second_group, unremapped).unwrap()),
            21,
            "the first listed as 2,1 stays"
        );
        assert_eq!(
            red(palettes.get(0).unwrap().palette.as_ref()),
            1,
            "1,1 is one of the twelve"
        );
    }

    #[test]
    fn a_remap_draws_a_sprite_in_a_palette_the_character_has_of_as_many_colours() {
        let palettes = listed_character(&[(0, 256), (2, 256), (3, 32)]);
        let source = palettes.remap_source(listed_on(1, 256)).unwrap();
        assert_eq!(
            source,
            RemapSource {
                id: FIRST,
                color_count: 256
            }
        );
        assert_eq!(red(palettes.remapped(source, PaletteId::new(1, 3)).unwrap()), 3);
        assert!(
            palettes.remapped(source, PaletteId::new(1, 4)).is_none(),
            "1,4 has 32 colours"
        );
        assert!(
            palettes.remapped(source, PaletteId::new(1, 5)).is_none(),
            "1,5 wasn't read"
        );
        assert!(palettes.remapped(source, PaletteId::new(2, 1)).is_none(), "nor 2,1");
        assert!(palettes.remapped(source, PaletteId::new(1, 0)).is_none());
        assert!(palettes.remapped(source, PaletteId::new(1, -1)).is_none());
        let small = palettes.remap_source(listed_on(4, 256)).unwrap();
        assert_eq!(small.color_count, 32, "the colours of the table's 1,4");
        assert_eq!(red(palettes.remapped(small, PaletteId::new(1, 4)).unwrap()), 4);
        assert!(palettes.remap_source(PaletteSource::Unknown).is_none());
    }

    #[test]
    fn an_sff_v1_sprite_goes_by_1_1_on_the_first_palette_and_else_by_no_source() {
        let palettes = block_character([STANDING, PORTRAIT], &[0, 2]);
        let first = palettes.remap_source(STANDING).unwrap();
        assert_eq!(
            first,
            RemapSource {
                id: FIRST,
                color_count: 256
            }
        );
        let own = palettes.remap_source(OWN_BLOCK).unwrap();
        assert_eq!(own.id, OWN_BLOCK_PALETTE, "only a remap of every palette reaches it");
        assert_eq!(own.color_count, 256);
        assert_eq!(red(palettes.remapped(own, PaletteId::new(1, 3)).unwrap()), 3);
    }

    #[test]
    fn a_block_sprite_sharing_with_the_standing_frame_or_portrait_shows_the_chosen_one() {
        let palettes = block_character([STANDING, PORTRAIT], &[0, 1, 3]);
        assert_eq!(red(&palettes.shown(1, STANDING, &own())), 2);
        assert_eq!(red(&palettes.shown(1, PORTRAIT, &own())), 2);
        assert_eq!(red(&palettes.shown(3, STANDING, &own())), 4);
        assert_eq!(red(&palettes.shown(1, OWN_BLOCK, &own())), 99, "a palette of its own");
        assert_eq!(
            red(&palettes.shown(2, STANDING, &own())),
            1,
            "pal3 wasn't read: the first that was"
        );
        let without_first = block_character([STANDING, PORTRAIT], &[1, 3]);
        assert_eq!(
            red(&without_first.shown(2, PORTRAIT, &own())),
            2,
            "the first read is pal2"
        );
    }

    /// Follows Ikemen-GO: a remap that draws every palette in 1,1, as an `ownpal` item's
    /// `remappal = 1,1` does, draws an SFF v1 sprite on the selectable palette in 1,1, though
    /// another was chosen; with no remap, it shows the one chosen.
    #[test]
    fn a_block_sprite_remapped_to_1_1_shows_1_1_whatever_was_chosen() {
        let palettes = block_character([STANDING, PORTRAIT], &[0, 1]);
        let every_palette_to_first = |_| Some(FIRST);
        assert_eq!(red(palettes.drawn_in(1, STANDING, every_palette_to_first).unwrap()), 1);
        assert_eq!(red(palettes.drawn_in(1, OWN_BLOCK, every_palette_to_first).unwrap()), 1);
        assert_eq!(
            red(palettes.drawn_in(1, STANDING, unremapped).unwrap()),
            2,
            "the one chosen"
        );
        assert_eq!(
            red(palettes.drawn_in(1, STANDING, remapped_to_chosen(1)).unwrap()),
            2,
            "state 5900's RemapPal of 1,1 to 1,2"
        );
    }

    #[test]
    fn a_block_sprite_keeps_its_own_without_an_act_or_a_sprite_to_share_with() {
        let unread = block_character([STANDING, PORTRAIT], &[]);
        assert!(unread.chosen_for(0, STANDING).is_none(), "no .act file was read");
        assert_eq!(unread.remap_source(STANDING).unwrap().id, OWN_BLOCK_PALETTE);
        let without_sprites = block_character([PaletteSource::Unknown, PaletteSource::Unknown], &[0]);
        assert!(
            without_sprites.chosen_for(0, STANDING).is_none(),
            "neither sprite is there"
        );
        let without_first = block_character([STANDING, PaletteSource::Unknown], &[2]);
        assert_eq!(
            red(&without_first.shown(0, STANDING, &own())),
            3,
            "without pal1, the first .act read stands in"
        );
        assert!(
            without_first.chosen_for(0, PORTRAIT).is_none(),
            "the portrait isn't there"
        );
    }
}
