//! [`SpriteFileReader`]: reads chosen sprites from a file, a part at a time,
//! without opening anything.
//!
//! It says which bytes it needs next, and whoever holds the file answers, when
//! they can. It keeps its place in between, so a walk through SFF v1 subheaders
//! can stop at the sprites wanted so far and go on when another is wanted.
//!
//! The format code is the same as a whole file's: [`SubHeaderWalk`] and the SFF v2
//! headers. A partial read doesn't give a [`SpriteFile`](crate::SpriteFile),
//! which could answer how many sprites a file has: it gives the sprites asked
//! for, and remembers where they are. It can also give an SFF v2 file's listed
//! palettes, and say which palette a sprite uses without reading the sprite. The
//! SFF v2 palette headers that choice reads are read once, as far as it needs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;

use mugen_file_system::ByteRange;
use mugen_geometry::{IVec2, Size};

use crate::encoding::{pcx, DecodedIndices, DecodedPixels, SpriteEncoding};
use crate::format::{
    pixels_data, ListedPaletteHeaders, OwnPalette, PaletteHeader, PcxPalette, SpriteEntry, SpriteFileHeader,
    SpriteFileVersion, SpriteHeader, SubHeaderContent, SubHeaderWalk, PALETTE_HEADER_LENGTH, SPRITE_HEADER_LENGTH,
    SUBHEADER_LENGTH, VERSION1_HEADER_LENGTH, VERSION2_HEADER_LENGTH,
};
use crate::{Palette, PaletteId, Sprite, SpriteError, SpriteId, SpritePixels};

/// Enough of a file's first bytes for either version: the version itself, and
/// what its walk or header start from.
const FILE_START_LENGTH: usize = if VERSION1_HEADER_LENGTH > VERSION2_HEADER_LENGTH {
    VERSION1_HEADER_LENGTH
} else {
    VERSION2_HEADER_LENGTH
};

/// What the reader needs next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadStep {
    /// Going through the file, with no idea how far: fetching ahead pays off.
    Walk(ByteRange),
    /// Exactly these bytes, and nothing after them is wanted.
    Read(ByteRange),
    /// Nothing, until another sprite is wanted.
    Idle,
}

/// What a reader knows of whether its file holds a sprite, without reading it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpriteLookup {
    /// Not yet: the walk has neither passed it nor ended.
    NotKnownYet,
    Held,
    /// The walk ended without passing it.
    Absent,
}

/// A sprite the reader has finished with.
#[derive(Clone, PartialEq, Debug)]
pub struct ReadSprite {
    pub id: SpriteId,
    /// [`SpriteError::MissingSprite`] when the file doesn't hold it.
    pub result: Result<Sprite, SpriteError>,
    pub palette_source: PaletteSource,
}

/// Which of its file's palettes a sprite uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteSource {
    /// SFF v1: the palette at the end of the block starting here. Sprites that say
    /// "same palette as before" share their block's.
    Block { start: usize },
    /// SFF v2: a palette of the file's list.
    Listed { id: PaletteId, color_count: usize },
    /// The file doesn't say.
    Unknown,
}

/// A palette of an SFF v2 file's list.
#[derive(Clone, PartialEq, Debug)]
pub struct ListedPalette {
    pub palette: Arc<Palette>,
    pub color_count: usize,
}

/// A palette the reader has finished with.
#[derive(Clone, PartialEq, Debug)]
pub struct ReadPalette {
    pub id: PaletteId,
    /// `None` when the file doesn't list it, as SFF v1 files never do.
    pub found: Option<ListedPalette>,
}

/// Where a sprite is in the file. It outlives the file's bytes, so reading the
/// sprite again needs no second walk.
#[derive(Clone, Debug)]
enum SpriteFileData {
    /// A link to itself or a later sprite.
    Empty { axis: IVec2 },
    /// An SFF v1 image.
    Pcx {
        axis: IVec2,
        block: Range<usize>,
        palette: PaletteLocation,
    },
    /// An SFF v2 image, with the palette slot its own header names, a linked sprite's too,
    /// which decides its palette.
    Encoded { entry: SpriteEntry, palette_slot: usize },
}

/// Where an SFF v1 image's palette is.
#[derive(Clone, Debug)]
enum PaletteLocation {
    Own,
    /// At the end of another sprite's block.
    Shared(Range<usize>),
    /// The block is too short for one: the last palette, if there was one, and
    /// no pixels.
    TooShort(Option<Range<usize>>),
}

/// How far the reader has got in the file's layout.
#[derive(Clone, Debug)]
enum Layout {
    /// The file's first bytes haven't been read.
    NotRead,
    Version1(SubHeaderWalk),
    /// The sprite headers are read when first needed, and looked through for
    /// the sprites of interest; they aren't kept. The palette headers read so far are.
    Version2 {
        header: SpriteFileHeader,
        looked_through: bool,
        palette_headers: ListedPaletteHeaders,
    },
    /// The file can't be read: every sprite gets this error.
    Unreadable(SpriteError),
}

/// A sprite being read.
#[derive(Clone, Debug)]
struct SpriteRead {
    id: SpriteId,
    location: SpriteFileData,
    step: SpriteReadStep,
    palette_source: PaletteSource,
}

/// The colours of a listed palette, being read.
#[derive(Clone, Debug)]
struct PaletteRead {
    id: PaletteId,
    color_count: usize,
    colors: Range<usize>,
}

impl SpriteFileData {
    /// Which palette the sprite uses, when its place in the file says.
    fn palette_source(&self) -> PaletteSource {
        match self {
            SpriteFileData::Pcx { block, palette, .. } => match palette {
                PaletteLocation::Own => PaletteSource::Block { start: block.start },
                PaletteLocation::Shared(owner) | PaletteLocation::TooShort(Some(owner)) => {
                    PaletteSource::Block { start: owner.start }
                }
                PaletteLocation::TooShort(None) => PaletteSource::Unknown,
            },
            SpriteFileData::Empty { .. } | SpriteFileData::Encoded { .. } => PaletteSource::Unknown,
        }
    }
}

#[derive(Clone, Debug)]
enum SpriteReadStep {
    Pixels,
    /// SFF v1: the last bytes of the block holding the palette.
    PcxPaletteTail {
        pixels: DecodedImage,
        block: Range<usize>,
    },
    /// SFF v1: the whole block holding the palette, when a marker isn't where
    /// the block's last bytes say.
    PcxPaletteBlock {
        pixels: DecodedImage,
        block: Range<usize>,
    },
    /// SFF v2: the palette headers from slot `first`, the first not read when the step began,
    /// up to slot `last`, the listed slot the sprite is drawn in, to find where its colours are.
    PaletteHeaders {
        pixels: DecodedImage,
        first: usize,
        last: usize,
    },
    PaletteColors {
        pixels: DecodedImage,
        colors: Range<usize>,
    },
}

/// Pixels waiting for their palette.
#[derive(Clone, Debug)]
struct DecodedImage {
    size: Size,
    axis: IVec2,
    indices: DecodedIndices,
}

/// Reads chosen sprites from one sprite file.
///
/// ```text
/// let mut reader = SpriteFileReader::new(&[small, large]);
/// reader.want(small);
/// loop {
///     match reader.next_step() {
///         ReadStep::Walk(range) | ReadStep::Read(range) => reader.supply(bytes_of(range)),
///         ReadStep::Idle => break,
///     }
/// }
/// let finished = reader.take_finished();
/// ```
#[derive(Clone, Debug)]
pub struct SpriteFileReader {
    /// Those remembered when the walk passes them, wanted or not, and where they are: `None`
    /// until found, and for those the file lacks. A character wants thousands.
    locations: HashMap<SpriteId, Option<SpriteFileData>>,
    wanted: VecDeque<SpriteId>,
    /// What is in `wanted`.
    wanted_ids: HashSet<SpriteId>,
    /// To be found, without reading them.
    sought: Vec<SpriteId>,
    palettes_wanted: VecDeque<PaletteId>,
    /// Whether every palette of an SFF v2 file's list is wanted, until its list is read and they
    /// join [`palettes_wanted`](Self::palettes_wanted).
    every_palette_wanted: bool,
    layout: Layout,
    current: Option<SpriteRead>,
    current_palette: Option<PaletteRead>,
    finished: VecDeque<ReadSprite>,
    finished_palettes: VecDeque<ReadPalette>,
    step: ReadStep,
    /// Memory for the next indexed sprite to be decoded into, given by [`Self::reuse_buffer`].
    spare_buffer: Vec<u8>,
}

impl SpriteFileReader {
    /// A reader that remembers where `interesting` sprites are when it passes
    /// them, so wanting them later costs nothing more than reading them.
    pub fn new(interesting: &[SpriteId]) -> Self {
        Self {
            locations: interesting.iter().map(|&id| (id, None)).collect(),
            wanted: VecDeque::new(),
            wanted_ids: HashSet::new(),
            sought: Vec::new(),
            palettes_wanted: VecDeque::new(),
            every_palette_wanted: false,
            layout: Layout::NotRead,
            current: None,
            current_palette: None,
            finished: VecDeque::new(),
            finished_palettes: VecDeque::new(),
            step: ReadStep::Idle,
            spare_buffer: Vec::new(),
        }
    }

    /// Gives memory for the next sprite it decodes to write its palette indices into, which
    /// that sprite then holds, such as the indices of one it gave before, once its image is made.
    /// What `buffer` holds doesn't matter; nothing is zeroed but what it grows by. It keeps one:
    /// a buffer given before and not used yet goes.
    pub fn reuse_buffer(&mut self, buffer: Vec<u8>) {
        self.spare_buffer = buffer;
    }

    /// The memory given by [`Self::reuse_buffer`] that no sprite has been decoded into yet, such
    /// as when the sprite asked for was absent, or empty; empty when it was used.
    pub fn unused_buffer(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.spare_buffer)
    }

    /// Asks for a sprite. The reader goes on through the file until it finds
    /// it, then reads it. Asking again while it is being read changes nothing. A
    /// sprite that isn't one of those it was told to remember is only found when
    /// the walk hasn't passed it yet.
    pub fn want(&mut self, id: SpriteId) {
        let in_progress = self.current.as_ref().is_some_and(|read| read.id == id);
        if !in_progress && self.wanted_ids.insert(id) {
            self.remember_when_passed(id);
            self.wanted.push_back(id);
            self.advance();
        }
    }

    /// Wants no sprite any more but `kept`, if that was wanted, and lets go of the pixels of
    /// another being read. Where the file's sprites are stays known, so one wanted later is read
    /// from there.
    pub fn want_no_sprite_but(&mut self, kept: Option<SpriteId>) {
        self.current.take_if(|read| Some(read.id) != kept);
        self.wanted.retain(|&id| Some(id) == kept);
        self.wanted_ids.retain(|&id| Some(id) == kept);
        self.advance();
    }

    /// Asks where a sprite is, without reading it. The reader goes on through the
    /// file until it knows, and [`Self::palette_source_of`] then says which palette
    /// the sprite uses.
    pub fn find(&mut self, id: SpriteId) {
        self.remember_when_passed(id);
        self.sought.push(id);
        self.advance();
    }

    /// Asks for a palette of an SFF v2 file's list.
    pub fn want_palette(&mut self, id: PaletteId) {
        self.palettes_wanted.push_back(id);
        self.advance();
    }

    /// Asks for every palette of an SFF v2 file's list, by its id, each once and after those
    /// already asked for, in the order the list has them. Each comes from
    /// [`take_finished_palette`](Self::take_finished_palette) as one asked for by its id does.
    /// An SFF v1 file lists none, so none comes.
    pub fn want_every_palette(&mut self) {
        self.every_palette_wanted = true;
        self.advance();
    }

    /// Which palette a sprite the walk has passed uses, for an SFF v1 file.
    pub fn palette_source_of(&self, id: SpriteId) -> PaletteSource {
        self.location(id)
            .map_or(PaletteSource::Unknown, SpriteFileData::palette_source)
    }

    /// Which palette a sprite the walk has passed uses, from `file`, the bytes this reader
    /// walks, without decoding it: as [`palette_source_of`](Self::palette_source_of) for an SFF
    /// v1 file, and for an SFF v2 one the listed palette decoding it would draw it in, from the
    /// file's palette headers, which it reads from `file` as far as they aren't read yet.
    /// `Unknown` where decoding would find none.
    pub fn palette_source_in(&mut self, id: SpriteId, file: &[u8]) -> PaletteSource {
        let Some(Some(SpriteFileData::Encoded { palette_slot, .. })) = self.locations.get(&id) else {
            return self.palette_source_of(id);
        };
        let Layout::Version2 {
            header,
            palette_headers,
            ..
        } = &mut self.layout
        else {
            return PaletteSource::Unknown;
        };
        let Some(last) = drawn_slot(*palette_slot, header) else {
            return PaletteSource::Unknown;
        };
        if last >= palette_headers.len() {
            let start = header
                .first_palette_header_offset
                .saturating_add(palette_headers.len().saturating_mul(PALETTE_HEADER_LENGTH));
            let first = palette_headers.len();
            if palette_headers
                .read_up_to(first, last, file.get(start..).unwrap_or_default())
                .is_err()
            {
                return PaletteSource::Unknown;
            }
        }
        match DrawnPalette::find(palette_headers, last) {
            Some(drawn) => drawn.source,
            None => PaletteSource::Unknown,
        }
    }

    /// The size of `id`'s image, from `file`, the bytes this reader walks, without decoding it:
    /// an SFF v1 image's PCX header, or an SFF v2 sprite's header. Zero for an empty or linked
    /// one. `None` for a sprite the walk hasn't passed, or a header `file` cuts short.
    pub fn size_of(&self, id: SpriteId, file: &[u8]) -> Option<Size> {
        match self.location(id)? {
            SpriteFileData::Empty { .. } => Some(Size::new(0, 0)),
            SpriteFileData::Pcx { block, .. } => pcx::image_size(file.get(block.start..)?).ok(),
            SpriteFileData::Encoded { entry, .. } => Some(entry.info.size),
        }
    }

    /// The most bytes the pixels of `id` take once decoded, from its header alone, as
    /// [`SpriteFile::most_decoded_bytes`](crate::SpriteFile::most_decoded_bytes): what making
    /// its image costs at most. Counted in 64 bits and saturating. `None` as for
    /// [`size_of`](Self::size_of).
    pub fn most_decoded_bytes_of(&self, id: SpriteId, file: &[u8]) -> Option<u64> {
        let size = self.size_of(id, file)?;
        let bytes_per_pixel = match self.location(id)? {
            SpriteFileData::Encoded { entry, .. } => entry.encoding.most_bytes_per_pixel(),
            SpriteFileData::Empty { .. } | SpriteFileData::Pcx { .. } => SpriteEncoding::Pcx.most_bytes_per_pixel(),
        };
        Some(
            u64::from(size.width)
                .saturating_mul(u64::from(size.height))
                .saturating_mul(bytes_per_pixel),
        )
    }

    /// Whether the file holds `id`, a sprite it was told to remember or asked to find, without
    /// reading it.
    pub fn lookup(&self, id: SpriteId) -> SpriteLookup {
        if self.location(id).is_some() {
            SpriteLookup::Held
        } else if self.layout_is_exhausted() {
            SpriteLookup::Absent
        } else {
            SpriteLookup::NotKnownYet
        }
    }

    fn remember_when_passed(&mut self, id: SpriteId) {
        self.locations.entry(id).or_insert(None);
    }

    /// What the reader needs next. Asking doesn't change anything.
    pub fn next_step(&self) -> ReadStep {
        self.step
    }

    /// Whether a sprite is being looked for or read.
    pub fn is_busy(&self) -> bool {
        self.step != ReadStep::Idle
    }

    /// Answers [`Self::next_step`] with the bytes of its range, shortened when
    /// the file ends first. Decoding a sprite happens here.
    pub fn supply(&mut self, bytes: &[u8]) {
        let result = match self.step {
            ReadStep::Idle => Ok(()),
            ReadStep::Walk(range) | ReadStep::Read(range) => self.take_bytes(range, bytes),
        };
        if let Err(error) = result {
            self.fail(error);
        }
        self.advance();
    }

    /// Answers [`Self::next_step`] by saying its range starts past the end of
    /// the file. The walk ends there, as it does reading a whole file.
    pub fn reached_end(&mut self) {
        match &mut self.layout {
            Layout::Version1(walk) if self.current.is_none() => {
                walk.end();
                self.advance();
            }
            _ => self.supply(&[]),
        }
    }

    /// Gives up on everything wanted: a read failed, so the file can't be read.
    /// Sprites wanted later try again.
    pub fn abandon(&mut self, error: SpriteError) {
        self.fail(error);
        self.advance();
    }

    /// A sprite the reader has finished with.
    pub fn take_finished(&mut self) -> Option<ReadSprite> {
        self.finished.pop_front()
    }

    /// A palette the reader has finished with.
    pub fn take_finished_palette(&mut self) -> Option<ReadPalette> {
        self.finished_palettes.pop_front()
    }

    /// Finishes what is being read and everything wanted with `error`.
    fn fail(&mut self, error: SpriteError) {
        if let Some(read) = self.current.take() {
            self.finish(read.id, Err(error.clone()), PaletteSource::Unknown);
        }
        self.wanted_ids.clear();
        while let Some(id) = self.wanted.pop_front() {
            self.finish(id, Err(error.clone()), PaletteSource::Unknown);
        }
        self.sought.clear();
        if let Some(read) = self.current_palette.take() {
            self.finish_palette(read.id, None);
        }
        while let Some(id) = self.palettes_wanted.pop_front() {
            self.finish_palette(id, None);
        }
        self.every_palette_wanted = false;
    }

    fn finish(&mut self, id: SpriteId, result: Result<Sprite, SpriteError>, palette_source: PaletteSource) {
        self.finished.push_back(ReadSprite {
            id,
            result,
            palette_source,
        });
    }

    fn finish_palette(&mut self, id: PaletteId, found: Option<ListedPalette>) {
        self.finished_palettes.push_back(ReadPalette { id, found });
    }

    fn location(&self, id: SpriteId) -> Option<&SpriteFileData> {
        self.locations.get(&id).and_then(Option::as_ref)
    }

    /// Remembers where a sprite is. The first sprite with an id wins, as in a
    /// whole file.
    fn remember(&mut self, id: SpriteId, location: SpriteFileData) {
        if let Some(slot @ None) = self.locations.get_mut(&id) {
            *slot = Some(location);
        }
    }

    /// Whether nothing more can be found in the file.
    fn layout_is_exhausted(&self) -> bool {
        match &self.layout {
            Layout::NotRead => false,
            Layout::Version1(walk) => walk.next_subheader().is_none(),
            Layout::Version2 { looked_through, .. } => *looked_through,
            Layout::Unreadable(_) => true,
        }
    }

    /// Whether a sprite asked about can still be found.
    fn is_seeking(&self) -> bool {
        !self.layout_is_exhausted() && self.sought.iter().any(|&id| self.location(id).is_none())
    }

    /// The bytes that take the walk through the file further.
    fn walk_step(&self) -> ReadStep {
        match &self.layout {
            Layout::NotRead => ReadStep::Walk(ByteRange::new(0, FILE_START_LENGTH as u64)),
            Layout::Version1(walk) => {
                let offset = walk.next_subheader().expect("the walk goes on");
                ReadStep::Walk(ByteRange::new(offset as u64, SUBHEADER_LENGTH as u64))
            }
            Layout::Version2 { header, .. } => ReadStep::Walk(ByteRange::new(
                header.first_sprite_header_offset as u64,
                header.number_of_sprites.saturating_mul(SPRITE_HEADER_LENGTH) as u64,
            )),
            Layout::Unreadable(_) => unreachable!("an unreadable file has nothing to walk"),
        }
    }

    fn pop_wanted(&mut self) {
        if let Some(id) = self.wanted.pop_front() {
            self.wanted_ids.remove(&id);
        }
    }

    /// Works out the next step, finishing whatever needs no more bytes.
    fn advance(&mut self) {
        self.step = loop {
            if let Some(read) = &self.current {
                break read.need(&self.layout);
            }
            if let Some(read) = &self.current_palette {
                break ReadStep::Read(byte_range(&read.colors));
            }
            if let Some(&id) = self.wanted.front() {
                if let Layout::Unreadable(error) = &self.layout {
                    let error = error.clone();
                    self.pop_wanted();
                    self.finish(id, Err(error), PaletteSource::Unknown);
                    continue;
                }
                if let Some(location) = self.location(id).cloned() {
                    self.pop_wanted();
                    self.start_read(id, location);
                    continue;
                }
                if self.layout_is_exhausted() {
                    self.pop_wanted();
                    self.finish(id, Err(SpriteError::MissingSprite(id)), PaletteSource::Unknown);
                    continue;
                }
                break self.walk_step();
            }
            if self.is_seeking() {
                break self.walk_step();
            }
            if self.palettes_wanted.is_empty() && !self.every_palette_wanted {
                break ReadStep::Idle;
            }
            match &self.layout {
                Layout::NotRead => break self.walk_step(),
                Layout::Version2 { header, .. } => {
                    break ReadStep::Read(ByteRange::new(
                        header.first_palette_header_offset as u64,
                        header.number_of_palettes.saturating_mul(PALETTE_HEADER_LENGTH) as u64,
                    ))
                }
                // No list: each palette wanted is finished, not found.
                Layout::Version1(_) | Layout::Unreadable(_) => {
                    self.every_palette_wanted = false;
                    if let Some(id) = self.palettes_wanted.pop_front() {
                        self.finish_palette(id, None);
                    }
                }
            }
        };
    }

    fn start_read(&mut self, id: SpriteId, location: SpriteFileData) {
        if let SpriteFileData::Empty { axis } = location {
            let palette = Arc::new(Palette::grayscale());
            let sprite = Sprite {
                size: Size::new(0, 0),
                axis,
                pixels: SpritePixels::Indexed {
                    indices: Vec::new(),
                    palette,
                    // As decoding no pixels gives.
                    largest_index: Some(Palette::TRANSPARENT_INDEX),
                },
            };
            self.finish(id, Ok(sprite), PaletteSource::Unknown);
            return;
        }
        self.current = Some(SpriteRead {
            id,
            palette_source: location.palette_source(),
            location,
            step: SpriteReadStep::Pixels,
        });
    }

    /// Takes the bytes of the current step.
    fn take_bytes(&mut self, range: ByteRange, bytes: &[u8]) -> Result<(), SpriteError> {
        if let Some(mut read) = self.current.take() {
            match read.take_bytes(&mut self.layout, bytes, &mut self.spare_buffer)? {
                ReadProgress::Continue => self.current = Some(read),
                ReadProgress::Finished(sprite) => self.finish(read.id, Ok(sprite), read.palette_source),
            }
            return Ok(());
        }
        if let Some(read) = self.current_palette.take() {
            let found = (bytes.len() >= read.colors.len()).then(|| ListedPalette {
                palette: Arc::new(PaletteHeader::palette(bytes)),
                color_count: read.color_count,
            });
            self.finish_palette(read.id, found);
            return Ok(());
        }
        match &self.layout {
            Layout::NotRead => self.read_file_start(bytes),
            Layout::Version1(_) => self.add_subheader(range, bytes),
            Layout::Version2 { .. } if matches!(self.step, ReadStep::Walk(_)) => self.read_sprite_headers(bytes),
            Layout::Version2 { .. } => self.read_palette_headers(bytes),
            Layout::Unreadable(_) => Ok(()),
        }
    }

    /// Looks for the next palette wanted in the file's list, once every palette it lists has
    /// joined those wanted, when every one is.
    fn read_palette_headers(&mut self, headers: &[u8]) -> Result<(), SpriteError> {
        let Layout::Version2 { header, .. } = &self.layout else {
            return Ok(());
        };
        if std::mem::take(&mut self.every_palette_wanted) {
            for index in 0..headers.len() / PALETTE_HEADER_LENGTH {
                let id = PaletteHeader::read(&headers[index * PALETTE_HEADER_LENGTH..])?.id;
                if !self.palettes_wanted.contains(&id) {
                    self.palettes_wanted.push_back(id);
                }
            }
        }
        let Some(id) = self.palettes_wanted.pop_front() else {
            return Ok(());
        };
        let colors = listed_palette_colors(headers, header, id)?;
        match colors {
            Some((color_count, colors)) => {
                self.current_palette = Some(PaletteRead {
                    id,
                    color_count,
                    colors,
                })
            }
            None => self.finish_palette(id, None),
        }
        Ok(())
    }

    fn read_file_start(&mut self, bytes: &[u8]) -> Result<(), SpriteError> {
        let layout = SpriteFileVersion::read(bytes).and_then(|version| match version {
            SpriteFileVersion::Version1 => SubHeaderWalk::start(bytes).map(Layout::Version1),
            SpriteFileVersion::Version2 => SpriteFileHeader::read(bytes).map(|header| Layout::Version2 {
                header,
                looked_through: false,
                palette_headers: ListedPaletteHeaders::default(),
            }),
        });
        match layout {
            Ok(layout) => self.layout = layout,
            Err(error) => self.layout = Layout::Unreadable(error),
        }
        Ok(())
    }

    fn add_subheader(&mut self, range: ByteRange, bytes: &[u8]) -> Result<(), SpriteError> {
        let Layout::Version1(walk) = &mut self.layout else {
            return Ok(());
        };
        if bytes.len() < SUBHEADER_LENGTH {
            walk.end();
            return Ok(());
        }
        walk.add(bytes, range.start as usize, None)?;
        let index = walk.sprites().len() - 1;
        let id = walk.sprites()[index].id;
        if self.locations.contains_key(&id) {
            let location = walked_sprite_data(walk, index);
            self.remember(id, location);
        }
        Ok(())
    }

    fn read_sprite_headers(&mut self, headers: &[u8]) -> Result<(), SpriteError> {
        let Layout::Version2 {
            header, looked_through, ..
        } = &mut self.layout
        else {
            return Ok(());
        };
        *looked_through = true;
        let header = *header;
        for start in (0..headers.len()).step_by(SPRITE_HEADER_LENGTH) {
            if start + SPRITE_HEADER_LENGTH > headers.len() {
                break;
            }
            let sprite_header = SpriteHeader::read(&headers[start..])?;
            if self.locations.contains_key(&sprite_header.id) {
                let location = header_sprite_data(headers, &header, start / SPRITE_HEADER_LENGTH, &sprite_header)?;
                self.remember(sprite_header.id, location);
            }
        }
        Ok(())
    }
}

fn byte_range(range: &Range<usize>) -> ByteRange {
    ByteRange::new(range.start as u64, (range.end - range.start) as u64)
}

/// How many colours the first palette listed as `id` says it has, and where they
/// are, following links to earlier palettes. `None` when it isn't there, or links
/// to no earlier palette.
fn listed_palette_colors(
    headers: &[u8],
    header: &SpriteFileHeader,
    id: PaletteId,
) -> Result<Option<(usize, Range<usize>)>, SpriteError> {
    let read = |index: usize| PaletteHeader::read(headers.get(index * PALETTE_HEADER_LENGTH..).unwrap_or_default());
    for index in 0..headers.len() / PALETTE_HEADER_LENGTH {
        let listed = read(index)?;
        if listed.id != id {
            continue;
        }
        let mut target = listed;
        let mut target_index = index;
        while target.is_linked() {
            if target.linked_index >= target_index {
                return Ok(None);
            }
            target_index = target.linked_index;
            target = read(target_index)?;
        }
        return Ok(Some((listed.color_count, header.palette_colors(&target))));
    }
    Ok(None)
}

/// Where the walk's sprite `index` is, following a link.
fn walked_sprite_data(walk: &SubHeaderWalk, index: usize) -> SpriteFileData {
    let sprite = &walk.sprites()[index];
    let axis = sprite.axis;
    if matches!(sprite.content, SubHeaderContent::Empty) {
        return SpriteFileData::Empty { axis };
    }
    let Some(image) = walk.image(index) else {
        return SpriteFileData::Empty { axis };
    };
    let block_of = |owner: usize| walk.image(owner).map(|image| image.block.clone());
    let palette = match image.palette {
        PcxPalette::Own => PaletteLocation::Own,
        PcxPalette::SharedFrom(owner) => match block_of(owner) {
            Some(block) => PaletteLocation::Shared(block),
            None => PaletteLocation::TooShort(None),
        },
        PcxPalette::TooShort(owner) => PaletteLocation::TooShort(owner.and_then(block_of)),
    };
    SpriteFileData::Pcx {
        axis,
        block: image.block.clone(),
        palette,
    }
}

/// Where the headers' sprite `index` is, following links to earlier sprites.
fn header_sprite_data(
    headers: &[u8],
    header: &SpriteFileHeader,
    index: usize,
    sprite_header: &SpriteHeader,
) -> Result<SpriteFileData, SpriteError> {
    let mut target = *sprite_header;
    let mut target_index = index;
    while target.is_linked() {
        // A link to itself or a later sprite shows nothing.
        if target.linked_index >= target_index {
            return Ok(SpriteFileData::Empty {
                axis: sprite_header.axis(),
            });
        }
        target_index = target.linked_index;
        let start = target_index * SPRITE_HEADER_LENGTH;
        target = SpriteHeader::read(headers.get(start..).ok_or(SpriteError::Truncated)?)?;
    }
    // The image is the one linked to; the palette slot stays the sprite's own, as Ikemen-GO
    // keeps a linked sprite's palette index.
    let palette_slot = sprite_header.palette_slot();
    let mut entry = target.entry(header);
    entry.id = sprite_header.id;
    entry.info.axis = sprite_header.axis();
    entry.palette = Some(palette_slot);
    Ok(SpriteFileData::Encoded { entry, palette_slot })
}

/// What taking some bytes did for a sprite being read.
enum ReadProgress {
    Continue,
    Finished(Sprite),
}

impl SpriteRead {
    /// The bytes this read needs next.
    fn need(&self, layout: &Layout) -> ReadStep {
        let read = match &self.step {
            SpriteReadStep::Pixels => match &self.location {
                SpriteFileData::Pcx { block, .. } => byte_range(block),
                SpriteFileData::Encoded { entry, .. } => byte_range(&entry.data),
                SpriteFileData::Empty { .. } => unreachable!("an empty sprite is never read"),
            },
            SpriteReadStep::PcxPaletteTail { block, .. } => {
                let tail = pcx::PALETTE_LENGTH + 1;
                ByteRange::new(block.end.saturating_sub(tail) as u64, tail as u64)
            }
            SpriteReadStep::PcxPaletteBlock { block, .. } => byte_range(block),
            SpriteReadStep::PaletteHeaders { first, last, .. } => {
                let Layout::Version2 { header, .. } = layout else {
                    unreachable!("only SFF v2 has palette headers")
                };
                let start = header
                    .first_palette_header_offset
                    .saturating_add(first.saturating_mul(PALETTE_HEADER_LENGTH));
                let length = (last + 1 - first).saturating_mul(PALETTE_HEADER_LENGTH);
                ByteRange::new(start as u64, length as u64)
            }
            SpriteReadStep::PaletteColors { colors, .. } => byte_range(colors),
        };
        ReadStep::Read(read)
    }

    /// Takes the bytes of its step; pixels are decoded into `spare_buffer`'s memory.
    fn take_bytes(
        &mut self,
        layout: &mut Layout,
        bytes: &[u8],
        spare_buffer: &mut Vec<u8>,
    ) -> Result<ReadProgress, SpriteError> {
        let step = std::mem::replace(&mut self.step, SpriteReadStep::Pixels);
        match step {
            SpriteReadStep::Pixels => self.take_pixels(layout, bytes, spare_buffer),
            SpriteReadStep::PcxPaletteTail { pixels, block } => match OwnPalette::from_tail(bytes) {
                Some(palette) => Ok(ReadProgress::Finished(pixels.with_palette(palette))),
                None => {
                    self.step = SpriteReadStep::PcxPaletteBlock { pixels, block };
                    Ok(ReadProgress::Continue)
                }
            },
            SpriteReadStep::PcxPaletteBlock { pixels, .. } => {
                let found = OwnPalette::find(bytes, &(0..bytes.len()));
                let palette = found.map_or_else(Palette::grayscale, |own| own.palette);
                Ok(ReadProgress::Finished(pixels.with_palette(palette)))
            }
            SpriteReadStep::PaletteHeaders { pixels, first, last } => {
                let Layout::Version2 { palette_headers, .. } = layout else {
                    return Err(SpriteError::Corrupt("palette sprite_header outside SFF v2"));
                };
                palette_headers.read_up_to(first, last, bytes)?;
                self.choose_palette(layout, pixels, last)
            }
            SpriteReadStep::PaletteColors { pixels, colors } => {
                if bytes.len() < colors.end - colors.start {
                    return Err(SpriteError::Truncated);
                }
                Ok(ReadProgress::Finished(
                    pixels.with_palette(PaletteHeader::palette(bytes)),
                ))
            }
        }
    }

    /// Draws `pixels` in the listed palette of slot `drawn`, once the palette headers are read
    /// up to it: its colours are read next. A slot without colours draws in a grey ramp, as the
    /// whole file's fallback does.
    fn choose_palette(
        &mut self,
        layout: &Layout,
        pixels: DecodedImage,
        drawn: usize,
    ) -> Result<ReadProgress, SpriteError> {
        let Layout::Version2 {
            header,
            palette_headers,
            ..
        } = layout
        else {
            return Err(SpriteError::Corrupt("palette sprite_header outside SFF v2"));
        };
        let Some(found) = DrawnPalette::find(palette_headers, drawn) else {
            return Ok(ReadProgress::Finished(pixels.with_palette(Palette::grayscale())));
        };
        self.palette_source = found.source;
        self.step = SpriteReadStep::PaletteColors {
            pixels,
            colors: header.palette_colors(&found.header),
        };
        Ok(ReadProgress::Continue)
    }

    fn take_pixels(
        &mut self,
        layout: &Layout,
        bytes: &[u8],
        spare_buffer: &mut Vec<u8>,
    ) -> Result<ReadProgress, SpriteError> {
        match &self.location {
            SpriteFileData::Empty { .. } => Err(SpriteError::Corrupt("an empty sprite has no pixels")),
            SpriteFileData::Pcx { axis, palette, .. } => {
                let axis = *axis;
                let size = pcx::image_size(bytes)?;
                let (pixels_end, next) = match palette {
                    PaletteLocation::Own => {
                        let own = OwnPalette::find(bytes, &(0..bytes.len())).ok_or(SpriteError::Truncated)?;
                        (own.marker, PcxPaletteSource::Known(Box::new(own.palette)))
                    }
                    PaletteLocation::Shared(block) => (bytes.len(), PcxPaletteSource::Block(block.clone())),
                    PaletteLocation::TooShort(Some(block)) => (0, PcxPaletteSource::Block(block.clone())),
                    PaletteLocation::TooShort(None) => (0, PcxPaletteSource::Known(Box::new(Palette::grayscale()))),
                };
                let data = pixels_data(0, pixels_end, bytes.len());
                let decoded = SpriteEncoding::Pcx.decode(&bytes[data], size, std::mem::take(spare_buffer))?;
                let image = DecodedImage::new(size, axis, decoded)?;
                Ok(match next {
                    PcxPaletteSource::Known(palette) => ReadProgress::Finished(image.with_palette(*palette)),
                    PcxPaletteSource::Block(block) => {
                        self.step = SpriteReadStep::PcxPaletteTail { pixels: image, block };
                        ReadProgress::Continue
                    }
                })
            }
            SpriteFileData::Encoded { entry, palette_slot } => {
                if bytes.len() < entry.data.end.saturating_sub(entry.data.start) {
                    return Err(SpriteError::Truncated);
                }
                let decoded = entry
                    .encoding
                    .decode(bytes, entry.info.size, std::mem::take(spare_buffer))?;
                let axis = entry.info.axis;
                match decoded {
                    DecodedPixels::Rgba { rgba, opaque } => Ok(ReadProgress::Finished(Sprite {
                        size: entry.info.size,
                        axis,
                        pixels: SpritePixels::TrueColor { rgba, opaque },
                    })),
                    DecodedPixels::Indices(indices) => {
                        let pixels = DecodedImage {
                            size: entry.info.size,
                            axis,
                            indices,
                        };
                        let Layout::Version2 {
                            header,
                            palette_headers,
                            ..
                        } = layout
                        else {
                            return Err(SpriteError::Corrupt("a sprite headers outside SFF v2"));
                        };
                        // The headers up to the slot it is drawn in: those not read yet are
                        // read next.
                        let Some(last) = drawn_slot(*palette_slot, header) else {
                            // A file that lists no palettes: the whole file's fallback.
                            return Ok(ReadProgress::Finished(pixels.with_palette(Palette::grayscale())));
                        };
                        if last < palette_headers.len() {
                            return self.choose_palette(layout, pixels, last);
                        }
                        self.step = SpriteReadStep::PaletteHeaders {
                            pixels,
                            first: palette_headers.len(),
                            last,
                        };
                        Ok(ReadProgress::Continue)
                    }
                }
            }
        }
    }
}

/// The listed palette an SFF v2 sprite is drawn in: the header of the slot whose own data holds
/// its colours, and the palette it counts as being on.
struct DrawnPalette {
    header: PaletteHeader,
    source: PaletteSource,
}

impl DrawnPalette {
    /// The palette of a sprite drawn in slot `drawn`, from `palette_headers`, read at least up to
    /// it. It counts as being on that slot's id, with as many colours as the header holding them
    /// says. `None` when the slot has no colours.
    fn find(palette_headers: &ListedPaletteHeaders, drawn: usize) -> Option<Self> {
        let listed = palette_headers.sources().get(drawn)?;
        let header = *palette_headers.get(listed.colors_from?)?;
        Some(Self {
            header,
            source: PaletteSource::Listed {
                id: listed.id,
                color_count: header.color_count,
            },
        })
    }
}

/// The listed slot an SFF v2 sprite whose header names `palette_slot` is drawn in, which the
/// palette headers must be read up to: that slot when the file lists it, else the first, as
/// Ikemen-GO does. `None` when the file lists no palettes.
fn drawn_slot(palette_slot: usize, header: &SpriteFileHeader) -> Option<usize> {
    if palette_slot < header.number_of_palettes {
        Some(palette_slot)
    } else {
        (header.number_of_palettes > 0).then_some(0)
    }
}

/// Where an SFF v1 sprite's palette comes from, once its pixels are read.
enum PcxPaletteSource {
    Known(Box<Palette>),
    Block(Range<usize>),
}

impl DecodedImage {
    fn new(size: Size, axis: IVec2, decoded: DecodedPixels) -> Result<Self, SpriteError> {
        match decoded {
            DecodedPixels::Indices(indices) => Ok(Self { size, axis, indices }),
            DecodedPixels::Rgba { .. } => Err(SpriteError::Corrupt("a PCX sprite with no palette indices")),
        }
    }

    fn with_palette(self, palette: Palette) -> Sprite {
        Sprite {
            size: self.size,
            axis: self.axis,
            pixels: SpritePixels::Indexed {
                indices: self.indices.indices,
                palette: Arc::new(palette),
                largest_index: self.indices.largest_index,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers a reader from `bytes`, and says how many bytes it was asked for.
    fn drive(reader: &mut SpriteFileReader, bytes: &[u8]) -> usize {
        let mut asked = 0;
        loop {
            let range = match reader.next_step() {
                ReadStep::Idle => return asked,
                ReadStep::Walk(range) | ReadStep::Read(range) => range,
            };
            asked += range.length as usize;
            if range.start > bytes.len() as u64 {
                reader.reached_end();
            } else {
                let end = range.end().min(bytes.len() as u64) as usize;
                reader.supply(&bytes[range.start as usize..end]);
            }
        }
    }

    #[test]
    fn a_file_that_isnt_one_fails_every_sprite_wanted() {
        let mut reader = SpriteFileReader::new(&[SpriteId::new(9000, 0)]);
        reader.want(SpriteId::new(9000, 0));
        drive(&mut reader, &[0; 64]);
        let finished = reader.take_finished().unwrap();
        assert_eq!(finished.result, Err(SpriteError::NotASpriteFile));
        assert!(!reader.is_busy());
    }

    #[test]
    fn nothing_is_read_until_a_sprite_is_wanted() {
        let reader = SpriteFileReader::new(&[SpriteId::new(9000, 0)]);
        assert_eq!(reader.next_step(), ReadStep::Idle);
    }

    #[test]
    fn a_failed_read_finishes_what_is_wanted_and_a_later_want_tries_again() {
        let id = SpriteId::new(9000, 0);
        let mut reader = SpriteFileReader::new(&[id]);
        reader.want(id);
        reader.abandon(SpriteError::Truncated);
        assert_eq!(reader.take_finished().unwrap().result, Err(SpriteError::Truncated));
        assert_eq!(reader.next_step(), ReadStep::Idle);
        reader.want(id);
        assert!(reader.is_busy());
    }
}
