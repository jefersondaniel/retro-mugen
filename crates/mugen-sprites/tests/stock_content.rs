//! Decodes every sprite of the sprite files in a M.U.G.E.N content folder.
//! Runs only when `RETRO_MUGEN_CONTENT` names that folder; the content is
//! never part of this repository.

use std::path::PathBuf;

use mugen_sprites::{SpriteFile, SpriteFileWriter, SpritePixels};

#[test]
fn decodes_every_sprite_of_the_content_folder() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut paths = Vec::new();
    find_sprite_files(&content, &mut paths);
    assert!(!paths.is_empty(), "no .sff files under {}", content.display());
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let file = SpriteFile::parse(bytes.into()).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for id in file.ids().collect::<Vec<_>>() {
            let image = file
                .decode(id)
                .unwrap_or_else(|error| panic!("{} {id:?}: {error}", path.display()));
            assert_eq!(
                image.to_rgba(true).len(),
                (image.size.width * image.size.height * 4) as usize
            );
            let decoded = match &image.pixels {
                SpritePixels::Indexed { indices, .. } => indices.len() as u64,
                SpritePixels::TrueColor { rgba, .. } => rgba.len() as u64,
            };
            let most = file.most_decoded_bytes(id).unwrap();
            assert!(
                decoded <= most,
                "{} {id:?}: {decoded} bytes, said at most {most}",
                path.display()
            );
        }
        eprintln!("{}: {} sprites ({:?})", path.display(), file.len(), file.version());
    }
}

/// The group of the portraits a select screen shows, which a select cache copies.
const PORTRAIT_GROUP: i32 = 9000;

#[test]
fn portraits_written_into_a_new_file_read_the_same() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut paths = Vec::new();
    find_sprite_files(&content, &mut paths);
    for path in paths {
        let file = SpriteFile::parse(std::fs::read(&path).unwrap().into()).unwrap();
        let portraits: Vec<_> = file.ids().filter(|id| id.group == PORTRAIT_GROUP).collect();
        let mut writer = SpriteFileWriter::new();
        for &id in &portraits {
            writer.add(id, &file.decode(id).unwrap()).unwrap();
        }
        let written = SpriteFile::parse(writer.into_bytes().unwrap().into()).unwrap();
        for &id in &portraits {
            assert_eq!(written.decode(id), file.decode(id), "{} {id:?}", path.display());
        }
        eprintln!("{}: {} portraits written again", path.display(), portraits.len());
    }
}

fn find_sprite_files(folder: &std::path::Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_sprite_files(&path, paths);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("sff"))
        {
            paths.push(path);
        }
    }
}
