//! Answers a [`SpriteFileReader`] from the [`FileCache`], one step at a time.

use mugen_file_system::{FileCache, RangeLookup, ReadAhead};
use mugen_sprites::{ReadStep, SpriteFileReader};

/// How many reads of parts of files may wait for an answer at once.
pub(super) const READS_IN_FLIGHT: usize = 4;
/// …once a host has shown it answers them with whole files, each of them a whole
/// download.
pub(super) const READS_IN_FLIGHT_WITHOUT_RANGES: usize = 1;
/// How many pixels may be decoded in one frame, so a slow device keeps its frame
/// rate. A sprite larger than this still takes one frame.
pub(super) const DECODED_PIXELS_PER_FRAME: u32 = 64 * 1024;

/// How many reads may wait for an answer on this host.
pub(super) fn reads_in_flight(files: &FileCache) -> usize {
    if files.host_ignores_ranges() {
        READS_IN_FLIGHT_WITHOUT_RANGES
    } else {
        READS_IN_FLIGHT
    }
}

/// What came of giving a reader what it needs next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ReaderStep {
    /// It got its bytes, and may need more.
    Moved,
    /// The bytes aren't there yet.
    Waiting,
    /// It needs nothing more now.
    Idle,
    /// The file isn't at this path.
    Missing,
}

/// Drops what was fetched for a reader that needs nothing more now.
pub(super) fn let_go_when_finished(reader: &SpriteFileReader, path: &str, files: &mut FileCache) {
    if !reader.is_busy() {
        files.release_range(path);
    }
}

/// Gives `reader` what it needs next from the file at `path`, and lets go of the file's bytes once
/// it has finished.
pub(super) fn advance_reader(
    reader: &mut SpriteFileReader,
    path: &str,
    files: &mut FileCache,
    reads_in_flight: usize,
) -> ReaderStep {
    let step = give_what_is_next(reader, path, files, reads_in_flight);
    if step == ReaderStep::Moved {
        let_go_when_finished(reader, path, files);
    }
    step
}

/// [`advance_reader`] for a caller that may want more of the file once the reader has finished, and
/// lets go of its bytes itself ([`let_go_when_finished`]).
pub(super) fn give_what_is_next(
    reader: &mut SpriteFileReader,
    path: &str,
    files: &mut FileCache,
    reads_in_flight: usize,
) -> ReaderStep {
    let (range, read_ahead) = match reader.next_step() {
        // Another reader may be going through this file: only a reader that has just
        // finished lets go of the bytes.
        ReadStep::Idle => return ReaderStep::Idle,
        ReadStep::Walk(range) => (range, ReadAhead::Growing),
        ReadStep::Read(range) => (range, ReadAhead::None),
    };
    if files.would_request(path, range) && files.range_reads_in_flight() >= reads_in_flight {
        return ReaderStep::Waiting;
    }
    // One of the places a search looks in: it reports a file found nowhere itself.
    match files.optional_read_range(path, range, read_ahead) {
        RangeLookup::Pending => ReaderStep::Waiting,
        RangeLookup::Ready(part) => {
            // A reader only asks for what is next: an answer that doesn't reach it
            // says the same as the file ending first.
            reader.supply(part.part(range).unwrap_or_default());
            ReaderStep::Moved
        }
        RangeLookup::PastEnd => {
            reader.reached_end();
            ReaderStep::Moved
        }
        RangeLookup::Missing => ReaderStep::Missing,
        RangeLookup::Failed(_) => {
            // No retries: whoever waits for the sprites sees them fail.
            reader.abandon(mugen_sprites::SpriteError::Corrupt(
                "the sprite file could not be fetched",
            ));
            ReaderStep::Waiting
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_file_system::{ByteRange, FileAnswer, RangeBytes};
    use mugen_sprites::SpriteId;

    use super::*;

    const FILE: &str = "chars/one/one.sff";
    /// An SFF v1 header without sprites.
    const HEADER_LENGTH: usize = 512;

    fn file_without_sprites() -> Vec<u8> {
        let mut bytes = vec![0u8; HEADER_LENGTH];
        bytes[..12].copy_from_slice(b"ElecbyteSpr\0");
        bytes[15] = 1;
        bytes
    }

    /// Answers what the cache has been asked for since the last call.
    fn serve(files: &mut FileCache, file: &[u8]) {
        for request in files.take_requests() {
            let answer = FileAnswer::FoundRange(RangeBytes {
                start: 0,
                bytes: file.into(),
                file_length: Some(file.len() as u64),
            });
            files.complete(request, answer);
        }
    }

    #[test]
    fn a_reader_with_nothing_to_do_leaves_what_another_fetched() {
        let mut files = FileCache::new();
        let range = ByteRange::new(0, 32);
        files.read_range(FILE, range, ReadAhead::Growing);
        serve(&mut files, &file_without_sprites());
        assert!(!files.would_request(FILE, range));

        let mut idle = SpriteFileReader::new(&[]);
        let step = advance_reader(&mut idle, FILE, &mut files, READS_IN_FLIGHT);
        assert_eq!(step, ReaderStep::Idle);
        assert!(
            !files.would_request(FILE, range),
            "the bytes belong to the other reader"
        );
    }

    #[test]
    fn a_reader_lets_go_of_what_it_fetched_when_it_finishes() {
        let file = file_without_sprites();
        let mut files = FileCache::new();
        let mut reader = SpriteFileReader::new(&[]);
        reader.want(SpriteId::new(0, 0));
        assert_eq!(
            advance_reader(&mut reader, FILE, &mut files, READS_IN_FLIGHT),
            ReaderStep::Waiting
        );
        serve(&mut files, &file);
        assert_eq!(
            advance_reader(&mut reader, FILE, &mut files, READS_IN_FLIGHT),
            ReaderStep::Moved
        );
        assert!(!reader.is_busy(), "a file without sprites ends the read");
        assert!(files.would_request(FILE, ByteRange::new(0, 32)));
    }
}
