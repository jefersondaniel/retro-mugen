//! [`FIGHT_SPRITE_BYTES`]: the memory a fight's sprite images have, and the one check a fight
//! makes against it before it starts.

use super::{FightSprites, LoadError};
use crate::MemoryBudget;

/// The most bytes the images of a fight's sprites take at once: its characters', survival's
/// members', its effects' and its fight screen's portraits, in the host's atlas pages. A sprite
/// no frame drew lately goes when room is needed and is read again from its file when it shows.
/// The stock game's characters take 1.4 million pixels, a byte each, and the median of two
/// community games' 8 and 12 million, so most fights fit whole; one community character takes
/// 92 million, more than a low-end device has memory for. What a frame draws may take more, for
/// as long as it draws it. Its share of the game's [`MemoryBudget`].
pub const FIGHT_SPRITE_BYTES: u64 = MemoryBudget::DEFAULT.fight_sprites();

const BYTES_PER_KILOBYTE: u64 = 1024;

/// Whether every character of a fight can show its largest sprite at once within `allowance`,
/// [`FIGHT_SPRITE_BYTES`] or more ([`MemoryBudget::largest_fight_sprites`]), which a fight needs
/// before it starts. Effects and helpers don't count: what they show at once can't be known
/// before, and goes over the allowance while it shows.
pub(super) fn check_largest_sprites_fit(sprites: &FightSprites, allowance: u64) -> Result<(), LoadError> {
    let needed = sprites
        .characters
        .iter()
        .chain(&sprites.seats)
        .map(|character| {
            let largest = character.source.largest().map_or(0, |largest| largest.bytes());
            largest.saturating_mul(character.characters.len() as u64)
        })
        .fold(0u64, u64::saturating_add);
    if needed <= allowance {
        return Ok(());
    }
    Err(LoadError::TooLarge {
        what: "the largest sprites of the fight's characters".to_string(),
        bytes: needed,
        allowance,
    })
}

impl LoadError {
    pub(super) fn describe_too_large(what: &str, bytes: u64, allowance: u64) -> String {
        format!(
            "{what} take {} kB at once, more than the {} kB a fight's sprites have",
            bytes / BYTES_PER_KILOBYTE,
            allowance / BYTES_PER_KILOBYTE,
        )
    }
}

#[cfg(test)]
mod tests {
    use mugen_sprites::SpriteId;

    use super::*;
    use crate::loading::{CharacterSpriteSource, CharacterSprites};
    use crate::tests::sprite_file_of_widths;

    /// The widest sprite of the test character, one row tall, a byte a pixel.
    const LARGEST: u8 = 200;

    /// Two characters showing sprites of one file whose largest takes [`LARGEST`] bytes.
    fn fight() -> FightSprites {
        let ids = [SpriteId::new(0, 0), SpriteId::new(0, 1)];
        let bytes = sprite_file_of_widths(&[(ids[0], 10), (ids[1], LARGEST)]);
        FightSprites {
            characters: vec![CharacterSprites {
                characters: vec![0, 1],
                chosen_palettes: vec![0, 0],
                source: CharacterSpriteSource::unread(bytes.into(), &ids, Default::default()),
                portraits: Vec::new(),
            }],
            seats: Vec::new(),
        }
    }

    #[test]
    fn a_fight_starts_when_every_characters_largest_sprite_fits_at_once() {
        assert!(check_largest_sprites_fit(&fight(), 2 * u64::from(LARGEST)).is_ok());
    }

    #[test]
    fn a_fight_whose_largest_sprites_cant_fit_at_once_is_refused() {
        let refused = check_largest_sprites_fit(&fight(), 2 * u64::from(LARGEST) - 1);
        assert!(matches!(
            refused,
            Err(LoadError::TooLarge { bytes, .. }) if bytes == 2 * u64::from(LARGEST)
        ));
    }
}
