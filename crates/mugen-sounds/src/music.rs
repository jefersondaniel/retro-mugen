//! [`MusicDefinition`]: background music named in a motif, storyboard or stage.

use mugen_file_system::{join, normalize};
use mugen_text::{TextSection, ValueSource};

/// A volume that plays music as loud as it was recorded, in percent.
pub const FULL_VOLUME_PERCENT: u32 = 100;

/// Background music and how it plays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MusicDefinition {
    /// The music file, from the content folder.
    pub path: String,
    /// Percent of the configured music volume.
    pub volume: u32,
    pub looping: bool,
    /// Where the loop starts, in sample frames. `None` is the start of the
    /// file.
    pub loop_start: Option<u64>,
    /// Where the loop ends, in sample frames. `None` is the end of the file.
    pub loop_end: Option<u64>,
}

impl MusicDefinition {
    /// Reads `<key>`, `<key>.volume`, `<key>.loop`, `<key>.loopstart` and
    /// `<key>.loopend`. Absent when no file is named. Options that hold no
    /// number (`volume =`) keep their defaults. Music loops unless `<key>.loop`
    /// is 0: a storyboard's too, where the docs say it doesn't. Follows Ikemen-GO.
    pub fn from_section(section: &TextSection, key: &str, folder: &str) -> Option<Self> {
        let path = section.text(key)?;
        Some(Self::with_options(
            join(folder, path),
            &section.key_group(key),
            MusicKeys {
                volume: "volume",
                looping: "loop",
                loop_start: "loopstart",
                loop_end: "loopend",
            },
        ))
    }

    /// Reads a stage's `[Music]`: `bgmusic`, `bgmvolume`, `bgmloop`,
    /// `bgmloopstart` and `bgmloopend`. Absent when no file is named. The path
    /// is from the content folder.
    pub fn from_stage_section(section: &TextSection) -> Option<Self> {
        let path = section.text("bgmusic")?;
        Some(Self::with_options(
            normalize(path),
            section,
            MusicKeys {
                volume: "bgmvolume",
                looping: "bgmloop",
                loop_start: "bgmloopstart",
                loop_end: "bgmloopend",
            },
        ))
    }

    /// Music named by a path alone, such as a `select.def` line's `music`: from the content
    /// folder, at full volume, looping from the start.
    pub fn looping(written: &str) -> Self {
        Self {
            path: normalize(written),
            volume: FULL_VOLUME_PERCENT,
            looping: true,
            loop_start: None,
            loop_end: None,
        }
    }

    fn with_options(path: String, options: &impl ValueSource, keys: MusicKeys) -> Self {
        let loop_start = options
            .integer(keys.loop_start)
            .filter(|&start| start > 0)
            .map(|start| start as u64);
        let loop_end = options
            .integer(keys.loop_end)
            .filter(|&end| end > 0)
            .map(|end| end as u64)
            .filter(|&end| loop_start.is_none_or(|start| end > start));
        Self {
            path,
            volume: options
                .integer(keys.volume)
                .map_or(FULL_VOLUME_PERCENT, |volume| volume.max(0) as u32),
            looping: options.integer(keys.looping).is_none_or(|looping| looping != 0),
            loop_start,
            loop_end,
        }
    }
}

/// What the options of some music are called where it is named.
struct MusicKeys {
    volume: &'static str,
    looping: &'static str,
    loop_start: &'static str,
    loop_end: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_text::TextFile;

    #[test]
    fn reads_music_with_defaults() {
        let file = TextFile::parse(
            "[Music]\ntitle.bgm = sound\\title.ogg\ntitle.bgm.volume =\ntitle.bgm.loopstart = 100\ntitle.bgm.loopend = 50\n",
        );
        let music = MusicDefinition::from_section(file.section("Music").unwrap(), "title.bgm", "").unwrap();
        assert_eq!(music.path, "sound/title.ogg");
        assert_eq!(music.volume, 100);
        assert!(music.looping);
        assert_eq!(music.loop_start, Some(100));
        assert_eq!(music.loop_end, None, "an end before the start is ignored");
        let empty = TextFile::parse("[Music]\ntitle.bgm =\n");
        assert!(MusicDefinition::from_section(empty.section("Music").unwrap(), "title.bgm", "").is_none());
    }

    #[test]
    fn reads_a_stages_music_keys() {
        let file = TextFile::parse(
            "[Music]\nbgmusic = sound\\fight.mp3\nbgmvolume = 50\nbgmloop = 0\nbgmloopstart = 10\nbgmloopend = 20\n",
        );
        let music = MusicDefinition::from_stage_section(file.section("Music").unwrap()).unwrap();
        assert_eq!(music.path, "sound/fight.mp3");
        assert_eq!(music.volume, 50);
        assert!(!music.looping);
        assert_eq!((music.loop_start, music.loop_end), (Some(10), Some(20)));
        let blank = TextFile::parse("[Music]\nbgmusic =\nbgmvolume = 100\n");
        assert!(MusicDefinition::from_stage_section(blank.section("Music").unwrap()).is_none());
    }

    #[test]
    fn reads_volume_and_loop_strictly() {
        let file = TextFile::parse(
            "[Music]\nbgm = \" a.mp3 \"\nbgm.volume = -5\nbgm.loop = 0\nbgm.loopstart = 0\nbgm.loopend = 30\n",
        );
        let music = MusicDefinition::from_section(file.section("Music").unwrap(), "bgm", "sound").unwrap();
        assert_eq!(music.path, "sound/a.mp3");
        assert_eq!(music.volume, 0);
        assert!(!music.looping);
        assert_eq!(music.loop_start, None);
        assert_eq!(music.loop_end, Some(30));
        let blank_loop = TextFile::parse("[Music]\nbgm = a.mp3\nbgm.loop =\nbgm.volume = 80x\n");
        let music = MusicDefinition::from_section(blank_loop.section("Music").unwrap(), "bgm", "").unwrap();
        assert!(music.looping, "a blank loop keeps the default");
        assert_eq!(music.volume, 80);
    }
}
