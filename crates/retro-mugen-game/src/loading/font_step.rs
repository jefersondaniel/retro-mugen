//! [`FontStep`]: a font is one file (FNT v1) or two (an FNT v2 `.def`,
//! then the sprite file or TrueType file it names).

use std::sync::Arc;

use mugen_file_system::FileCache;
use mugen_fonts::{Font, FontVersion2Definition, FontVersion2Kind, TrueTypeFont};

use super::{
    FileNeed, FileStep, FontFileContents, FontFormat, FontSpritesFormat, LoadError, LoadStep, Progress, TrueTypeFormat,
    WhenMissing,
};

/// A `fontN` to load: where its file is, and its `fontN.height`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FontNeed {
    pub file: FileNeed,
    pub height: Option<u32>,
}

/// Loads a font, whose output is `None` when it is not named or is skipped.
///
/// A font is loaded whole from each place it may be in turn: when the file found
/// there can't make a font, because it is broken or the sprite file it names is missing or
/// broken, the next place is tried. Only once none makes a font does the need's
/// [`WhenMissing`] decide.
pub struct FontStep {
    /// Where the font may be, and what to do without it. `None` when no font is named.
    need: Option<FontNeed>,
    /// How many of the need's candidates were found unable to make a font.
    tried: usize,
    /// Why the last font found couldn't make one, for the error when no place can: it is
    /// broken, or the file it names is missing or broken. `None` while every place tried had
    /// no font file at all.
    unusable: Option<LoadError>,
    /// The first file a found font named that is missing, as its search names it. Kept apart
    /// from [`Self::unusable`], which a later place's broken font replaces: the font is still
    /// left out for want of it, and that is said once no place makes the font.
    missing_named_file: Option<String>,
    /// Every path read or looked for, in order: the places' font files, and the files they
    /// name. Said when the font is left out because a file it needs is missing.
    looked_for: Vec<String>,
    part: FontPart,
}

/// The file a font is being read from now.
enum FontPart {
    /// The font file at one of its places.
    FontFile(FileStep<FontFormat>),
    /// The `.def` file is read; now its sprite file. The `.def` is parsed
    /// once, not again each frame while the sprite file arrives.
    Sprites(FileStep<FontSpritesFormat>),
    /// The `.def` file of a TrueType font is read; now the TrueType file.
    TrueType {
        step: FileStep<TrueTypeFormat>,
        definition: FontVersion2Definition,
    },
}

impl FontStep {
    pub fn new(need: Option<FontNeed>) -> Self {
        let part = FontPart::FontFile(font_file_at(need.as_ref(), 0));
        let looked_for = need
            .as_ref()
            .and_then(|need| need.file.candidates.first())
            .into_iter()
            .cloned()
            .collect();
        Self {
            need,
            tried: 0,
            unusable: None,
            missing_named_file: None,
            looked_for,
            part,
        }
    }

    /// The paths this step may be reading now: the places left for the font file, or the file
    /// its `.def` names.
    pub fn candidates(&self) -> &[String] {
        match &self.part {
            FontPart::FontFile(_) => self.need.as_ref().map_or(&[], |need| {
                &need.file.candidates[self.tried.min(need.file.candidates.len())..]
            }),
            FontPart::Sprites(step) => step.candidates(),
            FontPart::TrueType { step, .. } => step.candidates(),
        }
    }

    /// The place being tried couldn't make a font, for `failure`: tries the next, or, when
    /// none is left, ends as the need says.
    fn try_next(
        &mut self,
        failure: LoadError,
        files: &mut FileCache,
    ) -> Result<Progress<Option<Arc<Font>>>, LoadError> {
        let Some(need) = &self.need else {
            return Ok(Progress::Done(None));
        };
        // Its font file not being there says less than a font file that was there and failed.
        let font_file_absent = matches!(&failure, LoadError::Missing { what, .. } if *what == need.file.what);
        if let (LoadError::Missing { what, .. }, false, None) = (&failure, font_file_absent, &self.missing_named_file) {
            self.missing_named_file = Some(what.clone());
        }
        if !font_file_absent {
            self.unusable = Some(failure);
        }
        self.tried += 1;
        if self.tried < need.file.candidates.len() {
            self.looked_for.push(need.file.candidates[self.tried].clone());
            self.part = FontPart::FontFile(font_file_at(Some(need), self.tried));
            return self.poll(files);
        }
        self.exhausted(files)
    }

    /// No place made the font: ends as the need says, with why the last font found couldn't,
    /// or, when none was found, everywhere it was looked for. A font left out is reported once
    /// when it was found nowhere, or when a file it names is missing, with every path tried.
    fn exhausted(&mut self, files: &mut FileCache) -> Result<Progress<Option<Arc<Font>>>, LoadError> {
        let Some(need) = &self.need else {
            return Ok(Progress::Done(None));
        };
        if need.file.when_missing == WhenMissing::Skip {
            match (&self.unusable, &self.missing_named_file) {
                (None, _) => files.report_left_out(&need.file.candidates, || need.file.what.clone()),
                (Some(_), Some(missing)) => {
                    files.report_left_out_without(&self.looked_for, || need.file.what.clone(), || missing.clone())
                }
                // Font files that were found and are broken were never missing files.
                (Some(_), None) => {}
            }
        }
        let failure = self.unusable.take().unwrap_or_else(|| LoadError::Missing {
            what: need.file.what.clone(),
            candidates: need.file.candidates.clone(),
        });
        need.file.when_missing.apply(failure).map(Progress::Done)
    }
}

/// Looks for the font file at `need`'s candidate `index` alone, so that what is found there is
/// read whole before the next is tried.
fn font_file_at(need: Option<&FontNeed>, index: usize) -> FileStep<FontFormat> {
    let need = need.and_then(|need| {
        let candidate = need.file.candidates.get(index)?;
        Some(FileNeed::new(
            need.file.what.clone(),
            vec![candidate.clone()],
            WhenMissing::Fail,
        ))
    });
    FileStep::new(need, FontFormat)
}

impl LoadStep for FontStep {
    type Output = Option<Arc<Font>>;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<Self::Output>, LoadError> {
        let height = self.need.as_ref().and_then(|need| need.height);
        let polled = match &mut self.part {
            FontPart::FontFile(step) => match step.poll(files) {
                Ok(Progress::Waiting) => return Ok(Progress::Waiting),
                // No font named, or one named with nowhere to look: the need decides.
                Ok(Progress::Done(None)) => return self.exhausted(files),
                Ok(Progress::Done(Some(FontFileContents::Version1(font)))) => {
                    return Ok(Progress::Done(Some(Arc::new(Font::Bitmap(font)))))
                }
                Ok(Progress::Done(Some(FontFileContents::Version2 {
                    definition,
                    glyphs_path,
                }))) => {
                    let definition = definition.with_height(height);
                    self.part = match &definition.kind {
                        // A font's sprite file is looked for next to its `.def`
                        // only, and is as necessary as the font itself.
                        FontVersion2Kind::Bitmap { .. } => {
                            self.looked_for.push(glyphs_path.clone());
                            let need = FileNeed::new(
                                format!("the sprite file of the font {glyphs_path}"),
                                vec![glyphs_path],
                                WhenMissing::Fail,
                            );
                            FontPart::Sprites(FileStep::new(Some(need), FontSpritesFormat { definition }))
                        }
                        // A TrueType file is looked for next to its `.def`. Without it the
                        // font is still used, drawn with a font of the host's.
                        FontVersion2Kind::TrueType { .. } => {
                            let need = FileNeed::new(
                                format!("the TrueType file of the font {glyphs_path}"),
                                vec![glyphs_path],
                                WhenMissing::Fallback,
                            );
                            FontPart::TrueType {
                                step: FileStep::new(Some(need), TrueTypeFormat),
                                definition,
                            }
                        }
                    };
                    return self.poll(files);
                }
                Err(failure) => Err(failure),
            },
            FontPart::Sprites(step) => {
                let polled = step.poll(files);
                if !matches!(polled, Ok(Progress::Waiting)) {
                    // A font reads its glyphs from the file as long as it is used, and holds it
                    // itself: whoever lets go of the font needn't know of the file.
                    for path in step.candidates() {
                        files.release(path);
                    }
                }
                polled.map(|progress| progress.map(|font| font.map(|font| Arc::new(Font::Bitmap(font)))))
            }
            FontPart::TrueType { step, definition } => step.poll(files).map(|progress| {
                progress.map(|file| TrueTypeFont::new(definition, file).map(|font| Arc::new(Font::TrueType(font))))
            }),
        };
        match polled {
            // A failed fetch may hide a font that is there: never look past it.
            Err(failure @ LoadError::FetchFailed { .. }) => Err(failure),
            Err(failure) => self.try_next(failure, files),
            Ok(progress) => Ok(progress),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mugen_file_system::FileAnswer;
    use mugen_geometry::Size;

    use super::*;

    /// A bitmap font's `.def`, its glyphs `size` pixels.
    fn bitmap_definition(size: u32) -> Vec<u8> {
        format!("[FNT v2]\n[Def]\nType = bitmap\nSize = {size},{size}\nFile = label.sff\n").into_bytes()
    }

    /// An SFF v1 file with no sprites: a bitmap font with no glyphs.
    fn empty_sprite_file() -> Vec<u8> {
        const HEADER_LENGTH: usize = 512;
        const VERSION_MAJOR_AT: usize = 15;
        const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
        let mut bytes = vec![0u8; HEADER_LENGTH];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[VERSION_MAJOR_AT] = 1;
        bytes
    }

    /// Where `label.def` is looked for: beside a motif in `data/skin`, then in `data/`.
    fn places() -> Vec<String> {
        vec!["data/skin/label.def".to_string(), "data/label.def".to_string()]
    }

    /// Loads a font from `candidates` as `when_missing` says, with `files` there and
    /// `failing` paths whose fetch fails; gives what loading ends with and the paths asked for.
    fn load(
        candidates: Vec<String>,
        when_missing: WhenMissing,
        files: &HashMap<&str, Vec<u8>>,
        failing: &[&str],
    ) -> (Result<Option<Arc<Font>>, LoadError>, Vec<String>) {
        load_in(&mut FileCache::new(), candidates, when_missing, files, failing)
    }

    /// [`load`] through `cache`, which keeps what earlier loads learned.
    fn load_in(
        cache: &mut FileCache,
        candidates: Vec<String>,
        when_missing: WhenMissing,
        files: &HashMap<&str, Vec<u8>>,
        failing: &[&str],
    ) -> (Result<Option<Arc<Font>>, LoadError>, Vec<String>) {
        let need = FontNeed {
            file: FileNeed::new("the font label.def", candidates, when_missing),
            height: None,
        };
        let mut step = FontStep::new(Some(need));
        let mut asked = Vec::new();
        loop {
            match step.poll(cache) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(font)) => return (Ok(font), asked),
                Err(failure) => return (Err(failure), asked),
            }
            for request in cache.take_requests() {
                asked.push(request.path.clone());
                let answer = if failing.contains(&request.path.as_str()) {
                    FileAnswer::Failed("the disk is gone".to_string())
                } else {
                    files
                        .get(request.path.as_str())
                        .map_or(FileAnswer::NotFound, |bytes| FileAnswer::Found(bytes.as_slice().into()))
                };
                cache.complete(request, answer);
            }
        }
    }

    /// Loads `label.def` from its [`places`], left out when no place makes it.
    fn loaded(files: &HashMap<&str, Vec<u8>>) -> (Option<Arc<Font>>, Vec<String>) {
        let (font, asked) = load(places(), WhenMissing::Skip, files, &[]);
        (font.unwrap(), asked)
    }

    fn size_of(font: Option<Arc<Font>>) -> Size {
        match font.as_deref() {
            Some(Font::Bitmap(font)) => font.size,
            other => panic!("a bitmap font, not {other:?}"),
        }
    }

    #[test]
    fn a_font_whose_sprite_file_is_missing_gives_way_to_the_next_place() {
        let files = HashMap::from([
            ("data/skin/label.def", bitmap_definition(8)),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let (font, asked) = loaded(&files);
        assert_eq!(size_of(font), Size::new(10, 10), "the one in data/");
        assert_eq!(
            asked,
            [
                "data/skin/label.def",
                "data/skin/label.sff",
                "data/label.def",
                "data/label.sff"
            ]
        );
    }

    #[test]
    fn the_cache_holds_no_file_of_a_font_once_it_is_read() {
        let files = HashMap::from([
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let mut cache = FileCache::new();
        let place = || vec!["data/label.def".to_string()];
        for _ in 0..2 {
            let (font, asked) = load_in(&mut cache, place(), WhenMissing::Fail, &files, &[]);
            drop(font);
            assert_eq!(asked, ["data/label.def", "data/label.sff"], "each asked for again");
        }
    }

    #[test]
    fn a_broken_font_gives_way_to_the_next_place() {
        let files = HashMap::from([
            ("data/skin/label.def", b"[FNT v2]\n[Def]\nType = vector\n".to_vec()),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        assert_eq!(size_of(loaded(&files).0), Size::new(10, 10));
    }

    #[test]
    fn a_whole_font_beside_the_motif_is_the_one_taken() {
        let files = HashMap::from([
            ("data/skin/label.def", bitmap_definition(8)),
            ("data/skin/label.sff", empty_sprite_file()),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let (font, asked) = loaded(&files);
        assert_eq!(size_of(font), Size::new(8, 8));
        assert!(!asked.contains(&"data/label.def".to_string()), "{asked:?}");
    }

    #[test]
    fn a_font_no_place_can_make_is_left_out_when_it_may_be() {
        let files = HashMap::from([("data/skin/label.def", bitmap_definition(8))]);
        let mut cache = FileCache::new();
        let (font, asked) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert!(font.unwrap().is_none());
        assert_eq!(asked, ["data/skin/label.def", "data/skin/label.sff", "data/label.def"]);
        // One warning, once the places are used up, for the font and the file it needs.
        let reported = cache.take_missing_files();
        assert_eq!(
            reported,
            [mugen_file_system::MissingFile::NeedsMissing {
                what: "the font label.def".to_string(),
                missing: "the sprite file of the font data/skin/label.sff".to_string(),
                looked_for: asked,
            }]
        );
        assert_eq!(
            reported[0].to_string(),
            "the font label.def is left out, as the sprite file of the font data/skin/label.sff is missing; \
             looked for data/skin/label.def, data/skin/label.sff, data/label.def"
        );
        let (again, _) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert!(again.unwrap().is_none());
        assert!(cache.take_missing_files().is_empty(), "a second load says nothing new");
    }

    #[test]
    fn a_missing_sprite_file_is_told_of_even_when_a_later_place_is_broken() {
        let files = HashMap::from([
            ("data/skin/label.def", bitmap_definition(8)),
            ("data/label.def", b"[FNT v2]\n[Def]\nType = vector\n".to_vec()),
        ]);
        let mut cache = FileCache::new();
        let (font, asked) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert!(font.unwrap().is_none());
        assert_eq!(asked, ["data/skin/label.def", "data/skin/label.sff", "data/label.def"]);
        assert_eq!(
            cache.take_missing_files(),
            [mugen_file_system::MissingFile::NeedsMissing {
                what: "the font label.def".to_string(),
                missing: "the sprite file of the font data/skin/label.sff".to_string(),
                looked_for: asked,
            }]
        );
        let (again, _) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert!(again.unwrap().is_none());
        assert!(cache.take_missing_files().is_empty(), "a second load says nothing new");
    }

    #[test]
    fn fonts_found_broken_at_every_place_are_still_no_missing_file() {
        let files = HashMap::from([
            ("data/skin/label.def", b"[FNT v2]\n[Def]\nType = vector\n".to_vec()),
            ("data/label.def", b"[FNT v2]\n[Def]\nType = vector\n".to_vec()),
        ]);
        let mut cache = FileCache::new();
        let (font, _) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert!(font.unwrap().is_none());
        assert!(cache.take_missing_files().is_empty());
    }

    #[test]
    fn a_font_whose_sprite_file_is_missing_at_one_place_and_found_at_the_next_is_no_warning() {
        let files = HashMap::from([
            ("data/skin/label.def", bitmap_definition(8)),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let mut cache = FileCache::new();
        let (font, _) = load_in(&mut cache, places(), WhenMissing::Skip, &files, &[]);
        assert_eq!(size_of(font.unwrap()), Size::new(10, 10));
        assert!(cache.take_missing_files().is_empty());
    }

    #[test]
    fn a_broken_sprite_file_gives_way_to_the_next_place() {
        let files = HashMap::from([
            ("data/skin/label.def", bitmap_definition(8)),
            ("data/skin/label.sff", b"not a sprite file".to_vec()),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        assert_eq!(size_of(loaded(&files).0), Size::new(10, 10));
    }

    #[test]
    fn a_broken_fnt_file_gives_way_to_the_next_place() {
        let files = HashMap::from([
            ("data/skin/label.fnt", b"ElecbyteFnt\0 cut short".to_vec()),
            ("data/label.fnt", b"ElecbyteFnt\0 cut short too".to_vec()),
        ]);
        let candidates = vec!["data/skin/label.fnt".to_string(), "data/label.fnt".to_string()];
        let (font, asked) = load(candidates, WhenMissing::Skip, &files, &[]);
        assert!(font.unwrap().is_none());
        assert_eq!(asked, ["data/skin/label.fnt", "data/label.fnt"], "both tried");
    }

    #[test]
    fn a_failed_fetch_ends_the_search() {
        let files = HashMap::from([
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let (font, asked) = load(places(), WhenMissing::Skip, &files, &["data/skin/label.def"]);
        assert!(matches!(font, Err(LoadError::FetchFailed { .. })), "{font:?}");
        assert_eq!(asked, ["data/skin/label.def"], "what may be there is never passed over");
    }

    #[test]
    fn a_truetype_font_without_its_file_is_still_taken() {
        let definition = b"[FNT v2]\n[Def]\nType = truetype\nSize = 6,11\nFile = label.ttf\n".to_vec();
        let files = HashMap::from([
            ("data/skin/label.def", definition),
            ("data/label.def", bitmap_definition(10)),
            ("data/label.sff", empty_sprite_file()),
        ]);
        let (font, asked) = loaded(&files);
        assert!(
            matches!(font.as_deref(), Some(Font::TrueType(_))),
            "drawn with the bundled font"
        );
        assert!(!asked.contains(&"data/label.def".to_string()), "{asked:?}");
    }

    #[test]
    fn a_font_that_must_be_found_says_why_none_could_be_used() {
        // A broken font beside the motif, and none in data/: the broken one is the reason.
        let files = HashMap::from([("data/skin/label.def", b"[FNT v2]\n[Def]\nType = vector\n".to_vec())]);
        let (font, _) = load(places(), WhenMissing::Fail, &files, &[]);
        assert!(
            matches!(&font, Err(LoadError::Broken { path, .. }) if path == "data/skin/label.def"),
            "{font:?}"
        );
        // Found nowhere: everywhere it was looked for.
        let (font, _) = load(places(), WhenMissing::Fail, &HashMap::new(), &[]);
        assert!(
            matches!(&font, Err(LoadError::Missing { candidates, .. }) if *candidates == places()),
            "{font:?}"
        );
    }

    #[test]
    fn a_font_with_nowhere_to_look_ends_as_its_need_says() {
        let (font, asked) = load(Vec::new(), WhenMissing::Fail, &HashMap::new(), &[]);
        assert!(matches!(font, Err(LoadError::Missing { .. })), "{font:?}");
        assert!(asked.is_empty());
        let (font, asked) = load(Vec::new(), WhenMissing::Skip, &HashMap::new(), &[]);
        assert!(font.unwrap().is_none());
        assert!(asked.is_empty());
    }

    /// What the cache has to report once a font with no file anywhere has been looked for as
    /// `when_missing` says.
    fn reported_for_a_font_found_nowhere(when_missing: WhenMissing) -> Vec<mugen_file_system::MissingFile> {
        let need = FontNeed {
            file: FileNeed::new("the font label.def", places(), when_missing),
            height: None,
        };
        let mut step = FontStep::new(Some(need));
        let mut cache = FileCache::new();
        while let Ok(Progress::Waiting) = step.poll(&mut cache) {
            for request in cache.take_requests() {
                cache.complete(request, FileAnswer::NotFound);
            }
        }
        cache.take_missing_files()
    }

    #[test]
    fn a_font_left_out_is_reported_once_with_every_place_and_a_fallback_is_not() {
        let reported = reported_for_a_font_found_nowhere(WhenMissing::Skip);
        assert_eq!(
            reported,
            [mugen_file_system::MissingFile::LeftOut {
                what: "the font label.def".to_string(),
                looked_for: places(),
            }]
        );
        assert!(reported_for_a_font_found_nowhere(WhenMissing::Fallback).is_empty());
        assert!(
            reported_for_a_font_found_nowhere(WhenMissing::Fail).is_empty(),
            "its error says it"
        );
    }
}
