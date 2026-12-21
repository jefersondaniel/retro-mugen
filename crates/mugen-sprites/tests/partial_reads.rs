//! A sprite read in parts must match the same sprite decoded from the whole
//! file, on real files. They come from the folders named by `RETRO_MUGEN_CONTENT`
//! and `RETRO_MUGEN_EXTRA_CONTENT` (stock content and anything else kept outside
//! this repository). Each test does nothing when they aren't set.

use std::path::{Path, PathBuf};

use mugen_file_system::ByteRange;
use mugen_sprites::{
    PaletteSource, ReadStep, Sprite, SpriteFile, SpriteFileReader, SpriteFileVersion, SpriteId, SpritePixels,
};

const SMALL_PORTRAIT: SpriteId = SpriteId { group: 9000, image: 0 };
const LARGE_PORTRAIT: SpriteId = SpriteId { group: 9000, image: 1 };

fn sprite_files_in(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sprite_files_in(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("sff"))
        {
            found.push(path);
        }
    }
}

fn real_sprite_files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for variable in ["RETRO_MUGEN_CONTENT", "RETRO_MUGEN_EXTRA_CONTENT"] {
        if let Ok(folder) = std::env::var(variable) {
            sprite_files_in(Path::new(&folder), &mut found);
        }
    }
    found
}

/// The file as a host would give it: the bytes of a range, shortened at the end
/// of the file, or nothing past it.
fn answer(reader: &mut SpriteFileReader, bytes: &[u8], range: ByteRange) {
    if range.start > bytes.len() as u64 {
        reader.reached_end();
    } else {
        let end = range.end().min(bytes.len() as u64);
        reader.supply(&bytes[range.start as usize..end as usize]);
    }
}

/// Runs the reader until it wants nothing, and returns how many bytes it asked for.
fn run(reader: &mut SpriteFileReader, bytes: &[u8]) -> u64 {
    let mut asked = 0;
    loop {
        match reader.next_step() {
            ReadStep::Walk(range) | ReadStep::Read(range) => {
                asked += range.length;
                answer(reader, bytes, range);
            }
            ReadStep::Idle => return asked,
        }
    }
}

#[test]
fn sizes_found_without_decoding_match_the_whole_file() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let mut ids: Vec<SpriteId> = file.ids().collect();
        ids.sort_by_key(|id| (id.group, id.image));
        ids.dedup();
        let mut reader = SpriteFileReader::new(&ids);
        for &id in &ids {
            reader.find(id);
        }
        run(&mut reader, &bytes);
        for &id in &ids {
            let whole = file.info(id).map(|info| info.size);
            assert_eq!(reader.size_of(id, &bytes), whole, "{} {id:?}", path.display());
            assert_eq!(
                reader.most_decoded_bytes_of(id, &bytes),
                file.most_decoded_bytes(id),
                "{} {id:?}",
                path.display()
            );
        }
    }
}

#[test]
fn palettes_found_without_decoding_match_those_decoding_finds() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let mut ids: Vec<SpriteId> = file.ids().collect();
        ids.sort_by_key(|id| (id.group, id.image));
        ids.dedup();
        let mut reader = SpriteFileReader::new(&ids);
        for &id in &ids {
            reader.want(id);
            run(&mut reader, &bytes);
            let read = reader.take_finished().expect("the reader finished");
            // A true-colour sprite has no palette to find.
            if let Ok(Sprite {
                pixels: SpritePixels::Indexed { .. },
                ..
            }) = read.result
            {
                assert_eq!(
                    reader.palette_source_in(id, &bytes),
                    read.palette_source,
                    "{} {id:?}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn every_sprite_read_in_parts_matches_the_whole_file() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let mut ids: Vec<SpriteId> = file.ids().collect();
        ids.sort_by_key(|id| (id.group, id.image));
        ids.dedup();
        let mut reader = SpriteFileReader::new(&ids);
        for &id in &ids {
            reader.want(id);
            run(&mut reader, &bytes);
            let read = reader.take_finished().expect("the reader finished");
            assert_eq!(read.id, id);
            match (read.result, file.decode(id)) {
                (Ok(part), Ok(whole)) => {
                    assert_eq!(part, whole, "{} sprite {},{}", path.display(), id.group, id.image)
                }
                (Err(part), Err(whole)) => assert_eq!(part, whole, "{}", path.display()),
                (part, whole) => panic!(
                    "{} sprite {},{}: {part:?} but whole {whole:?}",
                    path.display(),
                    id.group,
                    id.image
                ),
            }
        }
    }
}

#[test]
fn a_walk_stops_at_the_small_portrait_and_goes_on_for_the_large_one() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        if !file.contains(SMALL_PORTRAIT) || !file.contains(LARGE_PORTRAIT) {
            continue;
        }
        let mut reader = SpriteFileReader::new(&[SMALL_PORTRAIT, LARGE_PORTRAIT]);
        reader.want(SMALL_PORTRAIT);
        let small_cost = run(&mut reader, &bytes);
        let small = reader.take_finished().expect("finished").result.expect("decoded");
        assert_eq!(small, file.decode(SMALL_PORTRAIT).unwrap(), "{}", path.display());

        reader.want(LARGE_PORTRAIT);
        run(&mut reader, &bytes);
        let large = reader.take_finished().expect("finished").result.expect("decoded");
        assert_eq!(large, file.decode(LARGE_PORTRAIT).unwrap(), "{}", path.display());

        // Wanting it again needs no walk: only its own bytes are read.
        let mut cost_of_second_read = 0;
        reader.want(LARGE_PORTRAIT);
        while let ReadStep::Read(range) = reader.next_step() {
            cost_of_second_read += range.length;
            answer(&mut reader, &bytes, range);
        }
        assert_eq!(reader.next_step(), ReadStep::Idle, "{}", path.display());
        assert_eq!(reader.take_finished().unwrap().result.unwrap(), large);
        assert!(
            small_cost < bytes.len() as u64 || bytes.len() < 4096,
            "{}: the small portrait read the whole file",
            path.display()
        );
        assert!(cost_of_second_read > 0);
    }
}

#[test]
fn a_file_without_a_sprite_answers_that_it_is_missing() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let absent = SpriteId::new(32123, 1);
        if file.contains(absent) {
            continue;
        }
        let mut reader = SpriteFileReader::new(&[absent]);
        reader.want(absent);
        run(&mut reader, &bytes);
        let read = reader.take_finished().expect("finished");
        assert!(read.result.is_err());
    }
}

#[test]
fn a_listed_palette_read_in_parts_matches_the_whole_file() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        for listed in file.palettes() {
            let mut reader = SpriteFileReader::new(&[]);
            reader.want_palette(listed.id);
            run(&mut reader, &bytes);
            let read = reader.take_finished_palette().expect("finished");
            let found = read.found.expect("listed");
            let expected = file.palette(listed.id).expect("listed");
            assert_eq!(found.palette, *expected, "{} {:?}", path.display(), listed.id);
        }
        if file.version() == SpriteFileVersion::Version1 {
            let mut reader = SpriteFileReader::new(&[]);
            reader.want_palette(mugen_sprites::PaletteId::new(1, 1));
            run(&mut reader, &bytes);
            assert_eq!(reader.take_finished_palette().expect("finished").found, None);
        }
    }
}

/// Wanting every palette reads each the file lists once, in the list's order, as the whole file
/// reads it; an SFF v1 file lists none.
#[test]
fn every_listed_palette_read_in_parts_matches_the_whole_file() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let mut reader = SpriteFileReader::new(&[]);
        reader.want_every_palette();
        run(&mut reader, &bytes);
        let mut read = Vec::new();
        while let Some(palette) = reader.take_finished_palette() {
            read.push(palette);
        }
        let mut listed_ids: Vec<mugen_sprites::PaletteId> = Vec::new();
        for listed in file.palettes() {
            if !listed_ids.contains(&listed.id) {
                listed_ids.push(listed.id);
            }
        }
        let read_ids: Vec<mugen_sprites::PaletteId> = read.iter().map(|palette| palette.id).collect();
        assert_eq!(read_ids, listed_ids, "{}", path.display());
        for palette in read {
            let found = palette.found.expect("listed");
            assert_eq!(
                found.palette,
                *file.palette(palette.id).expect("listed"),
                "{} {:?}",
                path.display(),
                palette.id
            );
        }
    }
}

#[test]
fn a_sprite_read_says_which_palette_it_uses_and_finding_one_reads_no_pixels() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let Some(id) = file
            .ids()
            .find(|id| file.decode(*id).is_ok_and(|sprite| sprite.size.width > 0))
        else {
            continue;
        };
        let mut reader = SpriteFileReader::new(&[]);
        reader.want(id);
        run(&mut reader, &bytes);
        let read = reader.take_finished().expect("finished");
        let mut finder = SpriteFileReader::new(&[]);
        finder.find(id);
        run(&mut finder, &bytes);
        match file.version() {
            SpriteFileVersion::Version1 => {
                assert!(
                    matches!(read.palette_source, PaletteSource::Block { .. }),
                    "{}",
                    path.display()
                );
                assert_eq!(finder.palette_source_of(id), read.palette_source, "{}", path.display());
            }
            SpriteFileVersion::Version2 => {
                if let mugen_sprites::SpritePixels::Indexed { palette, .. } = read.result.unwrap().pixels {
                    let PaletteSource::Listed { id: listed, .. } = read.palette_source else {
                        panic!("{}: an indexed sprite is on a listed palette", path.display());
                    };
                    assert_eq!(palette, *file.palette(listed).unwrap(), "{}", path.display());
                }
            }
        }
        assert!(finder.take_finished().is_none(), "nothing was read for it");
    }
}

/// A largest index a decoded sprite reports is the largest of its pixels; one of no pixels is 0.
fn assert_largest_index_is_exact(sprite: &Sprite, place: &str) {
    if let SpritePixels::Indexed {
        indices,
        largest_index: Some(largest_index),
        ..
    } = &sprite.pixels
    {
        let scanned = indices.iter().copied().max().unwrap_or(u8::MIN);
        assert_eq!(
            *largest_index, scanned,
            "{place}: the largest index reported against the pixels"
        );
    }
}

/// The largest index a decoded sprite reports, which sprites aren't compared by.
fn largest_index_of(sprite: &Result<Sprite, mugen_sprites::SpriteError>) -> Option<u8> {
    match sprite {
        Ok(Sprite {
            pixels: SpritePixels::Indexed { largest_index, .. },
            ..
        }) => *largest_index,
        _ => None,
    }
}

/// What a sprite gives back to decode the next into: its indices, written over with the largest
/// index, which a pixel the next one leaves unwritten would show.
fn used_memory(sprite: Sprite) -> Vec<u8> {
    match sprite.pixels {
        SpritePixels::Indexed { mut indices, .. } => {
            indices.fill(u8::MAX);
            indices
        }
        SpritePixels::TrueColor { .. } => Vec::new(),
    }
}

#[test]
fn every_sprite_decoded_into_used_memory_matches_and_knows_its_largest_index_exactly() {
    for path in real_sprite_files() {
        let bytes = std::fs::read(&path).expect("readable file");
        let Ok(file) = SpriteFile::parse(bytes.as_slice().into()) else {
            continue;
        };
        let mut ids: Vec<SpriteId> = file.ids().collect();
        ids.sort_by_key(|id| (id.group, id.image));
        ids.dedup();
        let mut reader = SpriteFileReader::new(&ids);
        let (mut whole_buffer, mut part_buffer) = (Vec::new(), Vec::new());
        for &id in &ids {
            let place = format!("{} sprite {},{}", path.display(), id.group, id.image);
            let whole = file.decode(id);
            let reused = file.decode_reusing(id, std::mem::take(&mut whole_buffer));
            assert_eq!(reused, whole, "{place}, decoded into used memory");
            assert_eq!(largest_index_of(&reused), largest_index_of(&whole), "{place}");
            reader.reuse_buffer(std::mem::take(&mut part_buffer));
            reader.want(id);
            run(&mut reader, &bytes);
            // A sprite the reader doesn't finish is `every_sprite_read_in_parts_matches_the_whole_file`'s.
            if let Some(read) = reader.take_finished() {
                assert_eq!(read.result, whole, "{place}, read in parts into used memory");
                assert_eq!(largest_index_of(&read.result), largest_index_of(&whole), "{place}");
                if let Ok(part) = read.result {
                    part_buffer = used_memory(part);
                }
            }
            if let Ok(sprite) = reused {
                assert_largest_index_is_exact(&sprite, &place);
                whole_buffer = used_memory(sprite);
            }
        }
    }
}
