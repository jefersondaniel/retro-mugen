//! [`ListedPalettesRead`]: the palettes a character's sprite file lists, read for the select
//! screen from the file's first bytes and its palette headers alone: an SFF v2 file's palettes
//! can be picked whether the character's `[Files]` names them or not, as Ikemen-GO lets them.
//!
//! A sprite file found nowhere, or one that can't be read, leaves the character with the
//! palettes its `.def` gives: the screens that draw it say what is wrong with the file.

use mugen_file_system::{ByteRange, FileCache, RangeLookup, ReadAhead};
use mugen_screens::SelectCharacter;
use mugen_sprites::{listed_palette_ids, PaletteListing, PALETTE_LISTING_START_LENGTH};

/// A sprite file's first bytes, which say where it lists its palettes.
const FILE_START: ByteRange = ByteRange {
    start: 0,
    length: PALETTE_LISTING_START_LENGTH as u64,
};

/// How far the read has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListingStep {
    /// The first bytes of the `candidate`th place the file may be.
    FileStart {
        candidate: usize,
    },
    /// The palette headers of the file found at the `candidate`th place.
    Headers {
        candidate: usize,
        range: ByteRange,
    },
    Ended,
}

/// The palettes one character's sprite file lists, on their way.
pub(super) struct ListedPalettesRead {
    /// Where the file may be, in the order to try.
    candidates: Vec<String>,
    step: ListingStep,
}

impl ListedPalettesRead {
    /// The read of `character`'s sprite file.
    pub(super) fn new(character: &SelectCharacter) -> Self {
        Self {
            candidates: character.sprite_candidates(),
            step: ListingStep::FileStart { candidate: 0 },
        }
    }

    /// Moves the read on, adding to `character` the palettes its file lists once they arrive,
    /// and says whether it has ended.
    pub(super) fn poll(&mut self, files: &mut FileCache, character: &mut SelectCharacter) -> bool {
        loop {
            let (candidate, range) = match self.step {
                ListingStep::Ended => return true,
                ListingStep::FileStart { candidate } => (candidate, FILE_START),
                ListingStep::Headers { candidate, range } => (candidate, range),
            };
            let Some(path) = self.candidates.get(candidate) else {
                // Found nowhere: whoever draws the character says so.
                self.step = ListingStep::Ended;
                return true;
            };
            // One of the places a search looks in: the screens that need the file report it
            // missing.
            let next = match files.optional_read_range(path, range, ReadAhead::None) {
                RangeLookup::Pending => return false,
                RangeLookup::Missing => match self.step {
                    ListingStep::FileStart { candidate } => ListingStep::FileStart {
                        candidate: candidate + 1,
                    },
                    _ => ListingStep::Ended,
                },
                RangeLookup::PastEnd | RangeLookup::Failed(_) => ListingStep::Ended,
                RangeLookup::Ready(part) => {
                    let bytes = part.part(range).unwrap_or_default();
                    match self.step {
                        ListingStep::FileStart { candidate } => match PaletteListing::read(bytes) {
                            Ok(PaletteListing::Headers(range)) if range.length > 0 => {
                                ListingStep::Headers { candidate, range }
                            }
                            _ => ListingStep::Ended,
                        },
                        _ => {
                            character.add_listed_palettes(listed_palette_ids(bytes));
                            ListingStep::Ended
                        }
                    }
                }
            };
            if next == ListingStep::Ended {
                files.release_range(path);
            }
            self.step = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_file_system::{FileAnswer, RangeBytes};
    use mugen_sprites::PaletteId;
    use mugen_text::TextFile;

    use super::*;

    /// A character with no `[Files] palN`, whose sprite file is `chars/a/a.sff`.
    fn character() -> SelectCharacter {
        let definition = TextFile::parse("[Files]\nsprite = a.sff\n");
        SelectCharacter::from_text("chars/a/a.def", &definition, mugen_text::NO_LANGUAGE).unwrap()
    }

    /// Answers each request from `file`, at `at` alone: every other place has nothing.
    fn serve(files: &mut FileCache, at: &str, file: &[u8]) {
        for request in files.take_requests() {
            let answer = if request.path == at {
                FileAnswer::FoundRange(RangeBytes {
                    start: 0,
                    bytes: file.into(),
                    file_length: Some(file.len() as u64),
                })
            } else {
                FileAnswer::NotFound
            };
            files.complete(request, answer);
        }
    }

    /// Polls `read` until it ends, answering from `file` at `at`.
    fn read_from(at: &str, file: &[u8]) -> SelectCharacter {
        let mut character = character();
        let mut read = ListedPalettesRead::new(&character);
        let mut files = FileCache::new();
        for _ in 0..character.sprite_candidates().len() * 2 + 2 {
            if read.poll(&mut files, &mut character) {
                return character;
            }
            serve(&mut files, at, file);
        }
        panic!("the read never ended");
    }

    /// The start of an SFF v2 file, then the headers of `palettes`: what the read needs, and no
    /// sprite or colour.
    fn sprite_file_listing(palettes: &[PaletteId]) -> Vec<u8> {
        const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
        /// The file's version, 2.01, lowest part first.
        const VERSION: [u8; 4] = [0, 1, 0, 2];
        const VERSION_AT: usize = 12;
        const PALETTE_TABLE_AT: usize = 44;
        const PALETTE_COUNT_AT: usize = 48;
        const PALETTE_HEADER_LENGTH: usize = 16;
        /// Where a palette's header has its group and item.
        const PALETTE_GROUP: usize = 0;
        const PALETTE_ITEM: usize = 2;
        let put_u32 = |bytes: &mut [u8], at: usize, value: usize| {
            bytes[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes())
        };
        let mut bytes = vec![0u8; PALETTE_LISTING_START_LENGTH];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[VERSION_AT..VERSION_AT + VERSION.len()].copy_from_slice(&VERSION);
        put_u32(&mut bytes, PALETTE_TABLE_AT, PALETTE_LISTING_START_LENGTH);
        put_u32(&mut bytes, PALETTE_COUNT_AT, palettes.len());
        for id in palettes {
            let mut header = [0u8; PALETTE_HEADER_LENGTH];
            header[PALETTE_GROUP..PALETTE_GROUP + 2].copy_from_slice(&(id.group as u16).to_le_bytes());
            header[PALETTE_ITEM..PALETTE_ITEM + 2].copy_from_slice(&(id.item as u16).to_le_bytes());
            bytes.extend_from_slice(&header);
        }
        bytes
    }

    #[test]
    fn an_sff_v2_file_s_group_1_palettes_can_be_picked() {
        let file = sprite_file_listing(&[PaletteId::new(1, 1), PaletteId::new(1, 3), PaletteId::new(9000, 1)]);
        let candidates = character().sprite_candidates();
        let character = read_from(candidates.last().unwrap(), &file);
        assert_eq!(character.palettes, 0b101, "found at the last place too");
    }

    #[test]
    fn a_file_found_nowhere_or_not_a_sprite_file_leaves_the_palettes_as_they_were() {
        assert_eq!(read_from("elsewhere.sff", &[]).palettes, 0);
        let first = character().sprite_candidates()[0].clone();
        assert_eq!(read_from(&first, b"not a sprite file").palettes, 0);
    }
}
