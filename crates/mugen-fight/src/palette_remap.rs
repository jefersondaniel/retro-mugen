//! [`PaletteRemaps`]: `RemapPal`, which has a player's sprites drawn in another of its palettes.
//!
//! The palette a side chose is the remap of its first palette to it, which a new round's state
//! 5900 writes again in the stock `common1.cns`.

use mugen_sprites::PaletteId;
use mugen_states::{CharacterStates, ExpressionPair, PaletteRemapParameters};

use crate::fight_tick::FightTick;

/// How many remaps a player has at once: up to 8, as the documentation of `RemapPal` gives for
/// 1.1. Ikemen-GO has no limit; 1.1's update history tells of this one:
/// https://mugenguild.com/forum/topics/update-history-1-0-1-1b-170262.0.html
pub const PALETTE_REMAPS: usize = 8;
/// A source group that stands for every palette, and a destination group that removes a remap.
const ANY_PALETTE: i32 = -1;

/// One palette drawn as another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PaletteRemap {
    /// `None` for every palette.
    pub source: Option<PaletteId>,
    pub destination: PaletteId,
}

/// A player's remaps: for a sprite's palette, the one of that palette, else the one of every
/// palette. They aren't followed from one to another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PaletteRemaps {
    remaps: [Option<PaletteRemap>; PALETTE_REMAPS],
}

impl PaletteRemaps {
    pub fn iter(&self) -> impl Iterator<Item = &PaletteRemap> {
        self.remaps.iter().flatten()
    }

    /// The palette `palette` is drawn in.
    pub fn palette_for(&self, palette: PaletteId) -> PaletteId {
        self.remapped_to(palette).unwrap_or(palette)
    }

    /// The palette a remap draws `palette` in, when one names it, even as itself, as a remap of
    /// every palette does its destination. `None` when none does.
    pub fn remapped_to(&self, palette: PaletteId) -> Option<PaletteId> {
        self.destination_of(Some(palette)).or_else(|| self.destination_of(None))
    }

    /// Where the remap of `source` goes, of every palette for `None`.
    fn destination_of(&self, source: Option<PaletteId>) -> Option<PaletteId> {
        self.iter()
            .find(|remap| remap.source == source)
            .map(|remap| remap.destination)
    }

    /// What one `RemapPal` does, by the rules its documentation gives. A source group of -1,
    /// `None` here, draws every palette in the destination and removes all other remaps. Any
    /// other source is drawn in the destination, in place of its remap if it has one, and of what
    /// one of every palette draws it in; a destination group of -1, `None` here, or one the same
    /// as the source draws it as itself again. With [`PALETTE_REMAPS`] already, a remap fails
    /// unless its source is remapped already. That a palette's own goes before one of every
    /// palette made earlier follows Ikemen-GO.
    pub fn remap(&mut self, source: Option<PaletteId>, destination: Option<PaletteId>) {
        let Some(source) = source else {
            self.remaps = Default::default();
            if let Some(destination) = destination {
                self.remaps[0] = Some(PaletteRemap {
                    source: None,
                    destination,
                });
            }
            return;
        };
        let existing = self
            .remaps
            .iter()
            .position(|remap| remap.is_some_and(|remap| remap.source == Some(source)));
        // Beside a remap of every palette, one drawn as itself needs a remap that says so.
        let destination = match destination {
            None if self.destination_of(None).is_some() => Some(source),
            Some(destination) if destination == source && self.destination_of(None).is_none() => None,
            written => written,
        };
        match destination {
            Some(destination) => {
                let remap = Some(PaletteRemap {
                    source: Some(source),
                    destination,
                });
                if let Some(place) = existing.or_else(|| self.remaps.iter().position(Option::is_none)) {
                    self.remaps[place] = remap;
                }
            }
            None => {
                if let Some(place) = existing {
                    self.remaps[place] = None;
                    self.remaps[place..].rotate_left(1);
                }
            }
        }
    }
}

/// A `remappal` that is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WrittenRemap {
    /// `None` for a group of -1, which draws a palette as itself.
    pub destination: Option<PaletteId>,
}

impl FightTick<'_> {
    /// What `remap_palette` writes, if it is written. A group below -1 or an item below 0 names no
    /// palette, and writes nothing. Follows Ikemen-GO.
    pub(crate) fn written_remap(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        remap_palette: ExpressionPair,
    ) -> Option<WrittenRemap> {
        let group = self.evaluate_int(slot, states, remap_palette[0]?);
        let item = remap_palette[1].map_or(0, |item| self.evaluate_int(slot, states, item));
        match (group, item) {
            (ANY_PALETTE, _) => Some(WrittenRemap { destination: None }),
            (group, item) if group >= 0 && item >= 0 => Some(WrittenRemap {
                destination: Some(PaletteId::new(group, item)),
            }),
            _ => None,
        }
    }

    /// `RemapPal`.
    pub(crate) fn remap_palette(&mut self, slot: usize, states: &CharacterStates, parameters: &PaletteRemapParameters) {
        let read = |pair: [Option<mugen_expressions::ExpressionId>; 2], tick: &mut Self| {
            let group = pair[0].map_or(ANY_PALETTE, |group| tick.evaluate_int(slot, states, group));
            let item = pair[1].map_or(0, |item| tick.evaluate_int(slot, states, item));
            (group != ANY_PALETTE).then(|| PaletteId::new(group, item))
        };
        let source = read(parameters.source, self);
        let destination = read(parameters.destination, self);
        self.world.players[slot].palette_remaps.remap(source, destination);
    }

    /// The remaps what `slot` makes with its own palette (`ownpal`), an explod or a projectile,
    /// keeps: a copy of those `slot` is drawn with now, with every palette drawn in the one
    /// `remap_palette` (`remappal`) names, when it names one of a group and item from 0. Follows
    /// Ikemen-GO.
    pub(crate) fn kept_palette_remaps(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        remap_palette: ExpressionPair,
    ) -> PaletteRemaps {
        let owner = self.world.players.palette_owner(slot);
        let mut remaps = self.world.players[owner].palette_remaps;
        let written = self.written_remap(slot, states, remap_palette);
        if let Some(destination) = written.and_then(|written| written.destination) {
            remaps.remap(None, Some(destination));
        }
        remaps
    }
}

crate::digest_fields!(PaletteRemap { source, destination });
crate::digest_fields!(PaletteRemaps { remaps });

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(item: i32) -> PaletteId {
        PaletteId::new(1, item)
    }

    #[test]
    fn a_remap_replaces_its_source_and_goes_when_it_is_the_same() {
        let mut remaps = PaletteRemaps::default();
        remaps.remap(Some(palette(1)), Some(palette(3)));
        remaps.remap(Some(palette(1)), Some(palette(4)));
        assert_eq!(remaps.palette_for(palette(1)), palette(4));
        assert_eq!(remaps.iter().count(), 1);
        remaps.remap(Some(palette(1)), Some(palette(1)));
        assert_eq!(remaps.palette_for(palette(1)), palette(1));
        assert_eq!(remaps.iter().count(), 0);
    }

    #[test]
    fn a_ninth_remap_fails_unless_its_source_is_remapped_already() {
        const NINTH: i32 = PALETTE_REMAPS as i32;
        let mut remaps = PaletteRemaps::default();
        for item in 0..NINTH {
            remaps.remap(Some(palette(item)), Some(palette(100 + item)));
        }
        let full = remaps;
        remaps.remap(Some(palette(NINTH)), Some(palette(200)));
        assert_eq!(remaps, full, "no room for a ninth");
        assert_eq!(remaps.palette_for(palette(NINTH)), palette(NINTH));
        remaps.remap(Some(palette(3)), Some(palette(200)));
        assert_eq!(
            remaps.palette_for(palette(3)),
            palette(200),
            "a source remapped already"
        );
        assert_eq!(remaps.iter().count(), PALETTE_REMAPS);
        remaps.remap(Some(palette(0)), None);
        assert_eq!(
            remaps.palette_for(palette(0)),
            palette(0),
            "removed by a destination of -1"
        );
        remaps.remap(Some(palette(NINTH)), Some(palette(201)));
        assert_eq!(
            remaps.palette_for(palette(NINTH)),
            palette(201),
            "which leaves room for another"
        );
        remaps.remap(None, None);
        assert_eq!(remaps, PaletteRemaps::default(), "every remap removed");
    }

    #[test]
    fn a_palettes_own_remap_goes_before_an_earlier_one_of_every_palette() {
        let mut remaps = PaletteRemaps::default();
        remaps.remap(None, Some(palette(5)));
        remaps.remap(Some(palette(1)), Some(palette(3)));
        assert_eq!(remaps.palette_for(palette(1)), palette(3));
        assert_eq!(remaps.palette_for(palette(2)), palette(5), "the others as before");
        for itself in [None, Some(palette(1))] {
            let mut remaps = remaps;
            remaps.remap(Some(palette(1)), itself);
            assert_eq!(remaps.palette_for(palette(1)), palette(1), "drawn as itself again");
            assert_eq!(remaps.palette_for(palette(2)), palette(5));
        }
    }

    #[test]
    fn every_palette_to_one_clears_the_rest() {
        let mut remaps = PaletteRemaps::default();
        remaps.remap(Some(palette(1)), Some(palette(3)));
        remaps.remap(None, Some(palette(5)));
        assert_eq!(remaps.palette_for(palette(2)), palette(5));
        assert_eq!(remaps.iter().count(), 1);
    }
}
