use mugen_backgrounds::BackgroundKind;
use mugen_elements::ElementType;
use mugen_fonts::{Font, TextAlignment, TrueTypeFile, TrueTypeFont};
use mugen_geometry::{IVec2, Size, Vec2};
use mugen_sounds::SoundId;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::*;
use crate::MotifFile;

/// `[Option Info]` and the options background of the stock 1280×720 motif.
const STOCK_MUGEN1: &str = "\
[Info]
localcoord = 1280,720
[Files]
font4 = arcade.def
[Option Info]
fadein.time = 10
fadeout.time = 10
title.offset = 640,38
title.font = 4,0,0
cursor.move.snd = 100,0
cursor.done.snd = 100,1
cancel.snd = 100,2

;-------------------
;Options screen background
[OptionBGdef]

[OptionBG 1]
type  = normal
spriteno = 100,0
start = 0,0
tile  = 1,1
velocity = -1, -1
";

/// `[Option Info]` of the stock 320×240 motif: only its sounds.
const STOCK_SYSTEM: &str = "\
[Info]
localcoord = 320,240
[Option Info]
cursor.move.snd = 100,0
cursor.done.snd = 100,1
cancel.snd = 100,2
";

fn motif(source: &str) -> MotifFile {
    MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(source), "en")
}

#[test]
fn reads_the_stock_mugen1_option_info() {
    let motif = motif(STOCK_MUGEN1);
    let options = &motif.options;
    assert_eq!(options.fade_in_time, 10);
    assert_eq!(options.fade_out_time, 10);
    assert_eq!(options.cursor_move_sound, Some(SoundId::new(100, 0)));
    assert_eq!(options.cursor_done_sound, Some(SoundId::new(100, 1)));
    assert_eq!(options.cancel_sound, Some(SoundId::new(100, 2)));
    assert_eq!(options.title.offset, Vec2::new(640.0, 38.0));
    let ElementType::Text { font, text } = &options.title.element_type else {
        panic!("the title writes text: {:?}", options.title.element_type);
    };
    assert_eq!((font.font, font.bank, font.alignment), (4, 0, TextAlignment::Center));
    assert_eq!(text, "", "the page's own title is written");
    assert!(motif.uses_font(4), "the title writes with font 4");
}

#[test]
fn the_stock_system_option_info_has_only_sounds_and_takes_the_default_fades() {
    let options = motif(STOCK_SYSTEM).options;
    assert_eq!(options.fade_in_time, DEFAULT_OPTION_FADE_TIME);
    assert_eq!(options.fade_out_time, DEFAULT_OPTION_FADE_TIME);
    assert_eq!(options.cursor_done_sound, Some(SoundId::new(100, 1)));
    assert!(!options.title.draws_something(), "the screen's own title");
}

#[test]
fn a_missing_or_empty_option_info_gives_the_defaults() {
    assert_eq!(motif("[Info]\n").options, OptionScreenDefinition::default());
    assert_eq!(motif("[Option Info]\n").options, OptionScreenDefinition::default());
    let default = OptionScreenDefinition::default();
    assert_eq!(default.fade_in_time, 10);
    assert_eq!(default.cancel_sound, None);
}

#[test]
fn the_pages_have_the_motifs_title_on_any_layer_or_else_the_screens_own() {
    let mut definition = OptionScreenDefinition::default();
    for layer in [0, 1] {
        definition.title.layer = layer;
        definition.title.element_type = ElementType::None;
        assert_eq!(definition.page_title(), OptionsTitle::BuiltIn, "layer {layer}");
        definition.title.element_type = ElementType::Static(SpriteId::new(5, 1));
        assert_eq!(definition.page_title(), OptionsTitle::Motif(&definition.title));
    }
}

#[test]
fn reads_a_title_sprite_its_placement_a_short_fade_and_no_sound() {
    let source = "\
[Option Info]
fadein.time = 0
fadeout.time = 25
title.spr = 5,1
title.offset = 160,20
title.facing = -1
title.scale = 0.5,0.5
cursor.move.snd = -1,0
";
    let options = motif(source).options;
    assert_eq!(options.fade_in_time, 0, "no fade-in, unlike the title's");
    assert_eq!(options.fade_out_time, 25);
    assert_eq!(options.cursor_move_sound, None, "a negative group is silent");
    assert_eq!(options.title.element_type, ElementType::Static(SpriteId::new(5, 1)));
    assert!(options.title.flip.horizontal);
    assert_eq!(options.title.scale, Vec2::splat(0.5));
}

#[test]
fn a_language_section_comes_first() {
    let source = "[Option Info]\ncancel.snd = 1,2\n[ja.Option Info]\ncancel.snd = 3,4\n";
    let japanese = MotifFile::from_text("system.def", &TextFile::parse(source), "ja");
    assert_eq!(japanese.options.cancel_sound, Some(SoundId::new(3, 4)));
}

#[test]
fn reads_the_options_background() {
    let background = motif(STOCK_MUGEN1).options_background;
    assert_eq!(background.sprite_file, None, "the motif's own sprites");
    let [element] = background.elements.as_slice() else {
        panic!("one element: {:?}", background.elements);
    };
    assert_eq!(
        element.kind,
        BackgroundKind::Normal {
            sprite: SpriteId::new(100, 0)
        }
    );
    assert_eq!(element.velocity, Vec2::new(-1.0, -1.0));
    let own = motif("[OptionBGdef]\nspr = options.sff\n[OptionBG 1]\ntype = normal\nspriteno = 1,0\n");
    assert_eq!(own.options_background.sprite_file.as_deref(), Some("options.sff"));
    assert!(motif("[Info]\n").options_background.elements.is_empty());
}

#[test]
fn the_options_font_is_as_tall_for_any_screen() {
    assert_eq!(options_font_height(1), 1, "a pixel at least");
    assert_eq!(options_font_height(120), 6, "half of 11, rounded to the nearest pixel");
    assert_eq!(options_font_height(240), 11);
    assert_eq!(options_font_height(480), 22);
    assert_eq!(options_font_height(600), 28, "rounded to the nearest pixel");
    assert_eq!(options_font_height(720), 33);
    assert_eq!(options_font_height(1080), 50);
}

#[test]
fn the_stand_in_is_the_stock_font_at_the_screens_height() {
    let font = options_font_stand_in(720);
    assert_eq!(font.size, Size::new(18, 33), "as wide for its height as the stock font");
    assert_eq!(options_font_stand_in(240).size, Size::new(6, 11));
    assert_eq!(options_font_stand_in(480).size, Size::new(12, 22));
    assert_eq!(font.spacing, IVec2::new(1, 0));
    assert!(font.smooth);
    assert_eq!(
        font.file,
        TrueTypeFile::Missing {
            name: OPTIONS_FONT_PATH.to_string()
        }
    );
}

/// A TrueType font's `Size` width doesn't say how wide its letters are, so only its height and
/// the spacing below its lines go into the layout's measures; its texts are measured apart.
#[test]
fn the_layout_is_measured_from_the_fonts_height_and_spacing() {
    let font = Font::TrueType(TrueTypeFont {
        size: Size::new(18, 33),
        spacing: IVec2::new(1, 2),
        offset: IVec2::ZERO,
        smooth: true,
        file: TrueTypeFile::HostFont,
    });
    let metrics = OptionsFontMetrics::of(&font, None);
    assert_eq!(metrics.line_height, 35);
    assert_eq!(metrics.units(11), 35, "a unit an eleventh of the line");
}
