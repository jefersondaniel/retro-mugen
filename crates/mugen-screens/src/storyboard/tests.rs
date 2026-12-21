use mugen_animations::AnimationFile;
use mugen_fonts::{FontSelection, TextAlignment};
use mugen_geometry::{Rectangle, Size, Vec2};
use mugen_input::{ButtonSet, PlayerButton, TickInput};
use mugen_sounds::{MusicDefinition, SoundId};
use mugen_sprites::Color;
use mugen_text::TextFile;

use super::*;
use crate::local_size::read_local_size;
use crate::ScreenFade;

const LOGO: &str = "\
[Info]
localcoord = 320,240
[SceneDef]
spr = logo.sff
[Scene 0]
fadein.time = 4
fadeout.time = 4
clearcolor = 255,255,255
layerall.pos = 160,120
layer0.anim = 0
sound0.value = 1,2
sound0.starttime = 1
bgm = music.ogg
end.time = 10
[Begin Action 0]
0,0, 0,0, -1
";

fn run(definition: &StoryboardDefinition, state: &mut StoryboardState, input: TickInput) -> Vec<StoryboardEvent> {
    state.tick(definition, &input)
}

#[test]
fn reads_the_logo_storyboard() {
    let definition = StoryboardDefinition::from_text("data/kfm/logo.def", &TextFile::parse(LOGO), "en");
    assert_eq!(definition.sprite_file, "data/kfm/logo.sff");
    let scene = &definition.scenes[0];
    assert_eq!(scene.end_time, 10);
    assert_eq!(scene.clear_color, Some(Color::new(255, 255, 255)));
    assert_eq!(scene.layer_all_position, Vec2::new(160.0, 120.0));
    assert_eq!(scene.layers[0].animation(), Some(0));
    assert!(matches!(&scene.music, MusicChange::Play(music) if music.path == "data/kfm/music.ogg"));
    assert!(
        matches!(&scene.music, MusicChange::Play(music) if music.looping),
        "music loops unless bgm.loop = 0, where the docs say it doesn't"
    );
}

#[test]
fn reads_scene_keys_and_inherits_from_the_previous_scene() {
    let definition = storyboard(
        "[Scene 0]\nend.time = 30\nfadein.time = 5\nfadeout.time = -6\nclearcolor = 10,20,30\nlayerall.pos = 4,8\nwindow = 1,2,100,50\nlayer0.anim = 0\nlayer0.offset = 3,4\nlayer0.starttime = 2\nlayer0.endtime = 20\nlayer1.anim = 0\nlayer1.endtime = -1\nlayer2.anim = 0\nlayer2.endtime = 0\nsound0.value = 5,1\nsound0.starttime = 3\nsound0.pan = 200\nbgm = music.ogg\n[Scene 1]\nend.time = -1\nbgm =\n[Scene 2]\nend.time = -4\n",
    );
    let first = &definition.scenes[0];
    assert_eq!(first.end_time, 30);
    assert_eq!(first.fade_in.time, 5);
    assert_eq!(first.fade_out.time, 0, "a negative fade time reads as 0");
    assert_eq!(first.clear_color, Some(Color::new(10, 20, 30)));
    assert_eq!(first.layer_all_position, Vec2::new(4.0, 8.0));
    assert_eq!(
        first.window,
        Some(Rectangle::new(1.0, 2.0, 101.0, 51.0)),
        "the right column and bottom row are inside"
    );
    let layer = &first.layers[0];
    assert_eq!(
        (layer.offset, layer.start_time, layer.end_time),
        (Vec2::new(3.0, 4.0), 2, Some(20))
    );
    let ends: Vec<Option<i32>> = first.layers.iter().map(|layer| layer.end_time).collect();
    assert_eq!(ends, [Some(20), None, None], "an endtime of 0 or below is no end");
    assert_eq!(first.sounds[0].sound, SoundId::new(5, 1));
    assert_eq!((first.sounds[0].start_time, first.sounds[0].pan), (3, 127));
    assert!(matches!(first.music, MusicChange::Play(_)));

    let second = &definition.scenes[1];
    assert_eq!(second.end_time, -1, "read as written: it ends at once, as 0 does");
    assert_eq!(second.music, MusicChange::Stop);
    assert_eq!(second.clear_color, first.clear_color);
    assert_eq!(second.layer_all_position, first.layer_all_position);
    assert_eq!(second.window, first.window);
    assert!(second.layers.is_empty() && second.sounds.is_empty());
    assert_eq!(definition.scenes[2].end_time, -4);
    assert_eq!(definition.scenes[2].music, MusicChange::Keep);
}

#[test]
fn a_negative_start_scene_reads_as_the_first() {
    let source = "[SceneDef]\nstartscene = -2\n[Scene 0]\n[Scene 1]\n";
    let definition = StoryboardDefinition::from_text("logo.def", &TextFile::parse(source), "en");
    assert_eq!(definition.start_scene, 0);
}

#[test]
fn a_backgrounds_own_sprite_file_is_read_from_the_storyboards_folder_once() {
    let source = "\
[SceneDef]
spr = logo.sff
[Scene 0]
bg.name = Sky
[Scene 1]
bg.name = Plain
[Scene 2]
bg.name = Sky
[Scene 3]
bg.name = Sea
[SkyDef]
spr = sky.sff
[Sky 0]
type = normal
spriteno = 0,0
[PlainDef]
[Plain 0]
type = normal
spriteno = 0,0
[SeaDef]
spr = sub/sea.sff
[Sea 0]
type = normal
spriteno = 0,0
";
    let definition = StoryboardDefinition::from_text("data/intro/intro.def", &TextFile::parse(source), "en");
    assert_eq!(
        definition.background_sprite_files,
        ["data/intro/sky.sff", "data/intro/sub/sea.sff"]
    );
    let files: Vec<Option<usize>> = definition
        .scenes
        .iter()
        .map(|scene| scene.background_sprite_file)
        .collect();
    assert_eq!(
        files,
        [Some(0), None, Some(0), Some(1)],
        "the plain one draws from logo.sff"
    );
}

#[test]
fn the_language_picks_info_scene_def_and_each_scene_by_its_exact_name() {
    let source = "\
[Info]
localcoord = 320,240
[ja.Info]
localcoord = 640,480
[SceneDef]
spr = base.sff
[ja.SceneDef]
spr = ja.sff
[Scene 0 intro]
end.time = 2
layer0.text = Base
layer0.font = 0
[ja.Scene 0 intro]
end.time = 5
layer0.text = Localized
layer0.font = 0
[Scene 1]
end.time = 3
[ja.Scene 2 orphan]
end.time = 9
[ja.Scene 1 other name]
end.time = 8
";
    let read = |language| StoryboardDefinition::from_text("data/logo.def", &TextFile::parse(source), language);
    let japanese = read("ja");
    assert_eq!(japanese.local_size, Size::new(640, 480));
    assert_eq!(japanese.sprite_file, "data/ja.sff");
    let ends: Vec<i32> = japanese.scenes.iter().map(|scene| scene.end_time).collect();
    assert_eq!(ends, [5, 3], "the plain scenes, in order; no localized-only scene");
    let text = |definition: &StoryboardDefinition| definition.scenes[0].layers[0].text().unwrap().text.clone();
    assert_eq!(text(&japanese), "Localized");

    let english = read("en");
    assert_eq!(english.local_size, Size::new(320, 240));
    assert_eq!(english.sprite_file, "data/base.sff");
    assert_eq!(
        english.scenes.iter().map(|scene| scene.end_time).collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(text(&english), "Base");
}

#[test]
fn an_empty_localized_section_leaves_nothing_of_the_plain_one() {
    let source = "\
[Info]
localcoord = 640,480
[ja.Info]
[SceneDef]
spr = base.sff
[ja.SceneDef]
[Scene 0]
end.time = 7
layer0.anim = 1
[ja.Scene 0]
[.Scene 0]
end.time = 9
";
    let read = |language| StoryboardDefinition::from_text("logo.def", &TextFile::parse(source), language);
    let japanese = read("ja");
    assert_eq!(
        japanese.local_size,
        Size::new(320, 240),
        "the default, not the plain section's"
    );
    assert_eq!(japanese.sprite_file, "");
    assert_eq!(japanese.scenes[0].end_time, 0);
    assert!(japanese.scenes[0].layers.is_empty());
    let plain = read(mugen_text::NO_LANGUAGE);
    assert_eq!(plain.scenes[0].end_time, 7, "no language reads the plain scene only");
    assert_eq!(plain.local_size, Size::new(640, 480));
}

#[test]
fn local_size_keeps_missing_parts_and_is_at_least_one_pixel() {
    let size = |info: &str| read_local_size(&TextFile::parse(&format!("[Info]\n{info}\n")), "en");
    assert_eq!(size(""), Size::new(320, 240));
    assert_eq!(size("localcoord = 640"), Size::new(640, 240));
    assert_eq!(size("localcoord = 0,-5"), Size::new(1, 1));
}

/// A storyboard of `scenes`, built rather than read, with no actions.
fn built(scenes: Vec<SceneDefinition>) -> StoryboardDefinition {
    StoryboardDefinition {
        path: "logo.def".to_string(),
        local_size: Size::new(320, 240),
        sprite_file: String::new(),
        sound_file: None,
        start_scene: 0,
        background_sprite_files: Vec::new(),
        fonts: Default::default(),
        scenes,
        animations: AnimationFile::default(),
    }
}

/// A scene that ends on `end_time` and writes nothing else.
fn scene_ending(end_time: i32) -> SceneDefinition {
    let mut scene = SceneDefinition::unwritten();
    scene.end_time = end_time;
    scene
}

/// A sound of group `group` that plays on tick `start_time` of its scene.
fn sound(group: i32, start_time: i32) -> SceneSound {
    SceneSound {
        sound: SoundId::new(group, 0),
        start_time,
        volume: 100.0,
        pan: 0,
    }
}

/// A layer of a scene, numbered 0, with `content`.
fn layer(content: SceneLayerContent, start_time: i32, end_time: Option<i32>) -> SceneLayer {
    SceneLayer {
        number: 0,
        content,
        offset: Vec2::ZERO,
        start_time,
        end_time,
    }
}

/// A text layer that writes `written` a character a tick.
fn text_layer(written: &str, start_time: i32, end_time: Option<i32>) -> SceneLayer {
    let text = SceneText {
        text: written.to_string(),
        font: FontSelection::default(),
        delay: 1,
    };
    layer(SceneLayerContent::Text(text), start_time, end_time)
}

/// The events and the fade of each tick, for `ticks` ticks of no input.
fn play(definition: &StoryboardDefinition, ticks: usize) -> Vec<(Vec<StoryboardEvent>, ScreenFade)> {
    let mut state = StoryboardState::new(definition);
    (0..ticks)
        .map(|_| {
            let events = run(definition, &mut state, TickInput::default());
            (events, state.fade())
        })
        .collect()
}

fn faded(level: u16, color: Color) -> ScreenFade {
    ScreenFade { level, color }
}

#[test]
fn plays_scenes_with_fades_sounds_and_music() {
    let music = MusicDefinition {
        path: "music.ogg".to_string(),
        volume: 100,
        looping: true,
        loop_start: None,
        loop_end: None,
    };
    let mut first = scene_ending(10);
    first.fade_in = SceneFade {
        time: 4,
        color: Color::BLACK,
    };
    first.fade_out = SceneFade {
        time: 4,
        color: Color::WHITE,
    };
    first.sounds.push(sound(1, 1));
    first.music = MusicChange::Play(music.clone());
    let mut second = scene_ending(2);
    second.music = MusicChange::Stop;
    let ticks = play(&built(vec![first, second]), 13);

    let events: Vec<&[StoryboardEvent]> = ticks.iter().map(|(events, _)| events.as_slice()).collect();
    assert_eq!(
        events[0],
        [StoryboardEvent::StopMusic, StoryboardEvent::PlayMusic(music)],
        "the music stops as the storyboard starts, then the scene's starts"
    );
    assert_eq!(
        events[1],
        [StoryboardEvent::PlaySound {
            sound: SoundId::new(1, 0),
            volume: 100.0,
            pan: 0
        }]
    );
    assert!(events[2..10].iter().all(|events| events.is_empty()));
    assert_eq!(events[10], [StoryboardEvent::StopMusic], "the second scene's empty bgm");
    assert!(events[11].is_empty());
    assert_eq!(events[12], [StoryboardEvent::StopMusic, StoryboardEvent::Finished]);

    let black = |level| faded(level, Color::BLACK);
    let white = |level| faded(level, Color::WHITE);
    let fades: Vec<ScreenFade> = ticks[..12].iter().map(|(_, fade)| *fade).collect();
    assert_eq!(
        fades,
        [
            black(0),
            black(64),
            black(128),
            black(192),
            black(256),
            black(256),
            white(192),
            white(128),
            white(64),
            white(0),
            black(256),
            black(256),
        ],
        "in from black over the first four ticks, out to white over the last four"
    );
}

#[test]
fn the_darker_fade_shows_where_the_fade_in_and_out_meet() {
    let mut scene = scene_ending(4);
    scene.fade_in = SceneFade {
        time: 4,
        color: Color::WHITE,
    };
    scene.fade_out = SceneFade {
        time: 2,
        color: Color::BLACK,
    };
    let fades: Vec<ScreenFade> = play(&built(vec![scene]), 4).into_iter().map(|(_, fade)| fade).collect();
    assert_eq!(
        fades,
        [
            faded(0, Color::WHITE),
            faded(64, Color::WHITE),
            faded(128, Color::BLACK),
            faded(0, Color::BLACK),
        ]
    );
}

#[test]
fn a_button_or_esc_skips_the_whole_storyboard_at_once() {
    let definition = built(vec![scene_ending(20), scene_ending(20)]);
    let skips = [
        TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::A)], false),
        TickInput::default().next([ButtonSet::EMPTY.with(PlayerButton::Start), ButtonSet::EMPTY], false),
        TickInput::default().next([ButtonSet::EMPTY; 2], true),
    ];
    for skip in skips {
        let mut state = StoryboardState::new(&definition);
        for _ in 0..3 {
            run(&definition, &mut state, TickInput::default());
        }
        assert_eq!(
            run(&definition, &mut state, skip),
            [StoryboardEvent::StopMusic, StoryboardEvent::Finished]
        );
    }
    let held = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
    let still_held = TickInput::default().next(held, false).next(held, false);
    let mut state = StoryboardState::new(&definition);
    run(&definition, &mut state, TickInput::default());
    assert!(
        run(&definition, &mut state, still_held).is_empty(),
        "only a press skips, not a button held"
    );
}

#[test]
fn a_skip_on_the_first_tick_ends_before_anything_plays() {
    let mut scene = scene_ending(5);
    scene.sounds.push(sound(1, 0));
    let definition = built(vec![scene]);
    let mut state = StoryboardState::new(&definition);
    let esc = TickInput::default().next([ButtonSet::EMPTY; 2], true);
    assert_eq!(
        run(&definition, &mut state, esc),
        [StoryboardEvent::StopMusic, StoryboardEvent::Finished]
    );
    assert_eq!(
        run(&definition, &mut state, TickInput::default()),
        [StoryboardEvent::Finished],
        "a finished storyboard stays finished"
    );
}

#[test]
fn a_scene_counts_as_started_after_its_first_tick() {
    let source = format!("{LOGO}[Scene 1]\nend.time = 3\nlayer0.anim = 0\nlayer0.starttime = 2\n");
    let definition = StoryboardDefinition::from_text("data/kfm/logo.def", &TextFile::parse(&source), "en");
    let animation = definition.animations.get(0).expect("action 0").clone();
    let mut state = StoryboardState::new(&definition);
    assert_eq!(state.started_scene(), None);
    run(&definition, &mut state, TickInput::default());
    assert_eq!(state.started_scene(), Some(0));
    assert!(state.layers[0].look(&animation).is_some());
    for _ in 1..11 {
        run(&definition, &mut state, TickInput::default());
    }
    assert_eq!(state.started_scene(), Some(1));
    assert_eq!(state.layers[0].look(&animation), None, "the layer starts at tick 2");
    run(&definition, &mut state, TickInput::default());
    run(&definition, &mut state, TickInput::default());
    assert!(state.layers[0].look(&animation).is_some());
}

#[test]
fn reads_text_layers_and_their_fonts() {
    let source = "[SceneDef]\nspr = logo.sff\nfont1 = small.fnt\nfont3 = big.fnt\n[Scene 0]\nend.time = 5\nlayer0.text = \"Hello\"\nlayer0.font = 1, 2, -1\nlayer0.textdelay = -3\nlayer1.text = Both\nlayer1.font = 3\nlayer1.textdelay = 4\nlayer2.text = Far\nlayer2.font = 12, 1\n";
    let definition = StoryboardDefinition::from_text("data/intro/logo.def", &TextFile::parse(source), "en");
    let layers = &definition.scenes[0].layers;
    let first = layers[0].text().expect("a text layer");
    assert_eq!(first.text, "Hello");
    assert_eq!((first.font.font, first.font.bank), (1, 2));
    assert_eq!(first.font.alignment, TextAlignment::Right);
    assert_eq!(first.delay, 0, "a negative delay shows the whole text at once");
    assert_eq!(
        layers[1].text().map(|text| (text.text.as_str(), text.delay)),
        Some(("Both", 4))
    );
    assert_eq!(layers[1].animation(), None);
    let far = layers[2].text().expect("a text layer");
    assert_eq!(
        (far.font.font, far.font.bank),
        (FontSelection::default().font, 1),
        "a font past font9 writes nothing"
    );
    assert!(definition.uses_font(1) && definition.uses_font(3));
    assert!(!definition.uses_font(0) && !definition.uses_font(12));
    assert_eq!(
        definition.font_candidates("small.fnt"),
        ["data/intro/small.fnt", "font/small.fnt"]
    );
}

#[test]
fn a_text_layer_writes_itself_out_over_time() {
    let source = "[SceneDef]\nspr = logo.sff\n[Scene 1]\nend.time = 20\nlayer0.text = \"Hi you\"\nlayer0.font = 0\nlayer0.textdelay = 2\nlayer0.starttime = 1\nlayer0.endtime = 9\n";
    let definition = StoryboardDefinition::from_text("logo.def", &TextFile::parse(source), "en");
    let text = definition.scenes[0].layers[0].text().unwrap().clone();
    let mut state = StoryboardState::new(&definition);
    let mut shown = Vec::new();
    for _ in 0..10 {
        run(&definition, &mut state, TickInput::default());
        shown.push(state.layers[0].text_look(&text).map(str::to_string));
    }
    let expected: Vec<Option<String>> = [
        None,
        Some("H"),
        Some("H"),
        Some("Hi"),
        Some("Hi"),
        Some("Hi "),
        Some("Hi "),
        Some("Hi y"),
        Some("Hi y"),
        None,
    ]
    .into_iter()
    .map(|part| part.map(str::to_string))
    .collect();
    assert_eq!(shown, expected);
}

fn storyboard(scenes: &str) -> StoryboardDefinition {
    let source = format!("[SceneDef]\nspr = logo.sff\n{scenes}[Begin Action 0]\n0,0, 0,0, -1\n");
    StoryboardDefinition::from_text("logo.def", &TextFile::parse(&source), "en")
}

/// Whether each layer of the first scene runs, tick by tick, for `ticks` ticks.
fn running(definition: &StoryboardDefinition, ticks: usize) -> Vec<Vec<bool>> {
    let mut state = StoryboardState::new(definition);
    (0..ticks)
        .map(|_| {
            run(definition, &mut state, TickInput::default());
            state.layers.iter().map(|layer| layer.running).collect()
        })
        .collect()
}

/// What the first layer's text shows, tick by tick, for `ticks` ticks.
fn texts(definition: &StoryboardDefinition, ticks: usize) -> Vec<Option<String>> {
    let text = definition.scenes[0].layers[0].text().unwrap().clone();
    let mut state = StoryboardState::new(definition);
    (0..ticks)
        .map(|_| {
            run(definition, &mut state, TickInput::default());
            state.layers[0].text_look(&text).map(str::to_string)
        })
        .collect()
}

#[test]
fn an_animation_layer_shows_from_its_start_up_to_its_end() {
    let animation = |start_time, end_time| layer(SceneLayerContent::Animation(0), start_time, end_time);
    let mut scene = scene_ending(6);
    scene.layers = vec![
        animation(2, Some(4)),
        animation(-3, None),
        animation(3, Some(2)),
        animation(0, Some(9)),
        layer(SceneLayerContent::Animation(-1), 0, None),
    ];
    let definition = built(vec![scene]);
    let ticks = running(&definition, 6);
    let column = |index: usize| ticks.iter().map(|layers| layers[index]).collect::<Vec<bool>>();
    assert_eq!(column(0), [false, false, true, true, false, false]);
    assert_eq!(column(1), [true; 6], "a negative start shows from the scene's start");
    assert_eq!(column(2), [false; 6], "an end before the start never shows");
    assert_eq!(column(3), [true; 6], "an end past the scene's shows to its end");
    assert_eq!(column(4), [false; 6], "a negative action shows nothing");
}

#[test]
fn a_text_layer_shows_from_its_start_up_to_its_end() {
    let shown = |layer: SceneLayer| {
        let mut scene = scene_ending(5);
        scene.layers.push(layer);
        texts(&built(vec![scene]), 5)
    };
    let expect = |parts: [Option<&str>; 5]| parts.map(|part| part.map(str::to_string)).to_vec();
    assert_eq!(
        shown(text_layer("Hello", 1, Some(4))),
        expect([None, Some("H"), Some("He"), Some("Hel"), None])
    );
    assert_eq!(
        shown(text_layer("Hello", -2, None)),
        expect([Some("H"), Some("He"), Some("Hel"), Some("Hell"), Some("Hello")]),
        "a text starting before the scene writes itself out from the scene's start"
    );
    assert_eq!(shown(text_layer("Hello", 3, Some(3))), expect([None; 5]));
}

#[test]
fn a_layer_reads_an_endtime_of_0_or_below_as_no_end() {
    let definition = storyboard(
        "[Scene 0]\nend.time = 4\nlayer0.anim = 0\nlayer0.endtime = -1\nlayer1.anim = 0\nlayer1.endtime = 0\nlayer2.anim = 0\nlayer2.endtime = -7\nlayer3.anim = 0\n",
    );
    let ends: Vec<Option<i32>> = definition.scenes[0].layers.iter().map(|layer| layer.end_time).collect();
    assert_eq!(ends, [None; 4]);
}

#[test]
fn a_sound_starting_at_minus_one_never_plays() {
    let definition = storyboard(
        "[Scene 0]\nend.time = 5\nsound0.value = 1,0\nsound0.starttime = -1\nsound1.value = 2,0\nsound1.starttime = 2\n",
    );
    let mut state = StoryboardState::new(&definition);
    let mut played = Vec::new();
    for tick in 0..5 {
        for event in run(&definition, &mut state, TickInput::default()) {
            if let StoryboardEvent::PlaySound { sound, .. } = event {
                played.push((tick, sound));
            }
        }
    }
    assert_eq!(played, [(2, SoundId::new(2, 0))]);
}

#[test]
fn a_scene_ending_at_0_or_below_shows_for_one_tick_then_the_next_starts() {
    let scene = |end_time, group| {
        let mut scene = scene_ending(end_time);
        scene.sounds.push(sound(group, 0));
        scene
    };
    let definition = built(vec![scene(-1, 1), scene(0, 2), scene(2, 3)]);
    let sounds = |group| vec![SoundId::new(group, 0)];
    assert_eq!(
        trace(&definition),
        [
            (0, sounds(1), false),
            (1, sounds(2), false),
            (2, sounds(3), false),
            (2, Vec::new(), false),
            (3, Vec::new(), true),
        ],
        "-1 ends at once, as 0 does"
    );
}

#[test]
fn no_ticks_are_left_once_a_scenes_time_is_up() {
    let left = |end_time, ticks| scene_ending(end_time).ticks_left_after(ticks);
    assert_eq!([left(3, 1), left(3, 3), left(3, 5)], [2, 0, 0]);
    assert_eq!([left(0, 1), left(-1, 1)], [0, 0]);

    let mut scene = scene_ending(3);
    scene.fade_out = SceneFade {
        time: 3,
        color: Color::WHITE,
    };
    let fades: Vec<ScreenFade> = play(&built(vec![scene]), 5).into_iter().map(|(_, fade)| fade).collect();
    let white = |level| faded(level, Color::WHITE);
    assert_eq!(
        fades,
        [white(171), white(86), white(0), white(0), white(0)],
        "the frame kept once the storyboard has finished stays at the fade-out's colour"
    );
}

#[test]
fn a_scene_keeps_the_parts_it_doesnt_write_of_the_one_before() {
    let definition = storyboard(
        "[Scene 0]\nwindow = 10,20,30,40\nlayerall.pos = 5,6\nclearcolor = 1,2,3\n[Scene 1]\nwindow = ,,50\nlayerall.pos = 7\nclearcolor = 9\n[Scene 2]\nwindow = 60\n[Scene 3]\nwindow = ,,70\n[Scene 4]\nwindow = 0,90,10,80\n",
    );
    let windows: Vec<Option<Rectangle>> = definition.scenes.iter().map(|scene| scene.window).collect();
    assert_eq!(
        windows,
        [
            Some(Rectangle::new(10.0, 20.0, 31.0, 41.0)),
            Some(Rectangle::new(10.0, 20.0, 51.0, 41.0)),
            None,
            Some(Rectangle::new(60.0, 20.0, 71.0, 41.0)),
            None,
        ],
        "a window part not written is the one before; right left of left, or a bottom above the \
         top, turns it off"
    );
    let second = &definition.scenes[1];
    assert_eq!(
        second.layer_all_position,
        Vec2::new(7.0, 0.0),
        "a written layerall.pos is read whole, as Ikemen-GO does"
    );
    assert_eq!(second.clear_color, Some(Color::new(9, 0, 0)));
    assert_eq!(definition.scenes[4].layer_all_position, Vec2::new(7.0, 0.0));

    let partial = storyboard("[Scene 0]\nwindow = 1,2\n[Scene 1]\nwindow = ,,3,4\n");
    assert_eq!(
        partial.scenes[0].window, None,
        "on only once all four parts are written"
    );
    assert_eq!(partial.scenes[1].window, Some(Rectangle::new(1.0, 2.0, 4.0, 5.0)));
}

#[test]
fn a_sound_keeps_a_fractional_volume_between_silent_and_full() {
    let volume = |written: &str| {
        let definition = storyboard(&format!("[Scene 0]\nend.time = 1\nsound0.value = 1,0\n{written}"));
        definition.scenes[0].sounds[0].volume
    };
    assert_eq!(volume("sound0.volumescale = 12.5\n"), 12.5);
    assert_eq!(volume("sound0.volumescale = 0\n"), 0.0);
    assert_eq!(volume("sound0.volumescale = 100\n"), 100.0);
    assert_eq!(volume("sound0.volumescale = -5\n"), 0.0);
    assert_eq!(volume("sound0.volumescale = 150\n"), 100.0);
    assert_eq!(volume(""), 100.0);
    assert_eq!(volume("sound0.volumescale = loud\n"), 100.0, "no number: full");
}

#[test]
fn a_layer_of_a_negative_action_never_starts_even_when_the_file_has_it() {
    let source =
        "[SceneDef]\nspr = logo.sff\n[Scene 0]\nend.time = 3\nlayer0.anim = -1\n[Begin Action -1]\n0,0, 0,0, -1\n";
    let definition = StoryboardDefinition::from_text("logo.def", &TextFile::parse(source), "en");
    assert!(definition.animations.get(-1).is_some());
    assert_eq!(running(&definition, 3), [[false]; 3]);
}

/// The scene and the sounds of each tick, and whether it finished, till it finishes.
fn trace(definition: &StoryboardDefinition) -> Vec<(usize, Vec<SoundId>, bool)> {
    /// More than any of these storyboards runs for.
    const MOST_TICKS: usize = 20;
    let mut state = StoryboardState::new(definition);
    let mut ticks = Vec::new();
    loop {
        let events = run(definition, &mut state, TickInput::default());
        let sounds = events
            .iter()
            .filter_map(|event| match event {
                StoryboardEvent::PlaySound { sound, .. } => Some(*sound),
                _ => None,
            })
            .collect();
        let finished = events.contains(&StoryboardEvent::Finished);
        ticks.push((state.scene, sounds, finished));
        if finished || ticks.len() > MOST_TICKS {
            return ticks;
        }
    }
}

#[test]
fn a_scene_of_zero_or_one_tick_shows_for_one_and_plays_its_first_tick() {
    let scene = |end_time, group| {
        let mut scene = scene_ending(end_time);
        scene.sounds.push(sound(group, 0));
        scene
    };
    let definition = built(vec![scene(0, 1), scene(1, 2), scene(-3, 3), scene(2, 4)]);
    let sounds = |group| vec![SoundId::new(group, 0)];
    assert_eq!(
        trace(&definition),
        [
            (0, sounds(1), false),
            (1, sounds(2), false),
            (2, sounds(3), false),
            (3, sounds(4), false),
            (3, Vec::new(), false),
            (4, Vec::new(), true),
        ]
    );
}

#[test]
fn a_last_scene_of_zero_ticks_plays_its_first_tick_then_finishes() {
    let mut last = scene_ending(0);
    last.sounds.push(sound(1, 0));
    assert_eq!(
        trace(&built(vec![last])),
        [(0, vec![SoundId::new(1, 0)], false), (1, Vec::new(), true)],
        "Ikemen-GO plays a scene's first tick, sounds included, however short it is"
    );

    let mut past_the_last = built(vec![scene_ending(3)]);
    past_the_last.start_scene = 4;
    let mut state = StoryboardState::new(&past_the_last);
    assert_eq!(
        run(&past_the_last, &mut state, TickInput::default()),
        [StoryboardEvent::StopMusic, StoryboardEvent::Finished]
    );
}

/// Follows Ikemen-GO: a fade goes through the whole colour written, each part read as
/// `clearcolor`'s are.
#[test]
fn a_scenes_fades_keep_the_whole_colour_they_write() {
    for (written, color) in [
        ("", Color::BLACK),
        ("fadein.col =\nfadeout.col =\n", Color::BLACK),
        ("fadein.col = 0,0,0\nfadeout.col = 0,0,0\n", Color::BLACK),
        ("fadein.col = 255,255,255\nfadeout.col = 255, 255, 255\n", Color::WHITE),
        (
            "fadein.col = 240,240,240\nfadeout.col = 240,240,240\n",
            Color::new(240, 240, 240),
        ),
        ("fadein.col = 128,0,0\nfadeout.col = 128\n", Color::new(128, 0, 0)),
        ("fadein.col = 0,,7\nfadeout.col = ,,7\n", Color::new(0, 0, 7)),
        (
            "fadein.col = 256,-1,300\nfadeout.col = 256,-1,300\n",
            Color::new(0, 255, 44),
        ),
        ("fadein.col = red\nfadeout.col = red\n", Color::BLACK),
    ] {
        let definition = storyboard(&format!("[Scene 0]\n{written}"));
        let scene = &definition.scenes[0];
        assert_eq!([scene.fade_in.color, scene.fade_out.color], [color; 2], "{written:?}");
    }
}

#[test]
fn a_clear_colour_is_kept_until_a_scene_writes_minus_one() {
    let definition = storyboard(
        "[Scene 0]\n[Scene 1]\nclearcolor = 0,0,0\n[Scene 2]\n[Scene 3]\nclearcolor = 256,-1,300\n[Scene 4]\nclearcolor = -1\n[Scene 5]\n[Scene 6]\nclearcolor = -5,10,10\n[Scene 7]\nclearcolor = 1,2,3\n[Scene 8]\nclearcolor = red\n",
    );
    let colors: Vec<Option<Color>> = definition.scenes.iter().map(|scene| scene.clear_color).collect();
    assert_eq!(
        colors,
        [
            None,
            Some(Color::new(0, 0, 0)),
            Some(Color::new(0, 0, 0)),
            Some(Color::new(0, 255, 44)),
            None,
            None,
            None,
            Some(Color::new(1, 2, 3)),
            None,
        ],
        "the first scene doesn't clear; parts past 0 to 255 keep their lowest eight bits; a red \
         below 0, or none to read, clears nothing"
    );
}

#[test]
fn a_layer_with_a_text_and_an_animation_shows_both() {
    let source = "[SceneDef]\nspr = logo.sff\n[Scene 0]\nend.time = 10\nlayer0.anim = 7\nlayer0.text = \"Both\"\n\
                  layer0.textdelay = 2\nlayer0.starttime = 2\nlayer0.endtime = 6\nlayer1.anim = -1\nlayer1.text = Text\n\
                  layer2.anim = 7\n[Begin Action 7]\n0,0, 0,0, 3\n0,1, 0,0, 3\n";
    let definition = StoryboardDefinition::from_text("logo.def", &TextFile::parse(source), "en");
    let layers = &definition.scenes[0].layers;
    assert_eq!(layers[0].animation(), Some(7));
    assert_eq!(layers[0].text().map(|text| text.text.as_str()), Some("Both"));
    assert_eq!(
        layers[1].content,
        SceneLayerContent::Text(layers[1].text().expect("a text").clone()),
        "a negative action is no animation"
    );
    assert_eq!(layers[2].text(), None, "an animation alone");
    let animation = definition.animations.get(7).expect("its action").clone();
    let text = layers[0].text().expect("a text").clone();
    let mut state = StoryboardState::new(&definition);
    let mut shown = Vec::new();
    for _ in 0..7 {
        run(&definition, &mut state, TickInput::default());
        let layer = &state.layers[0];
        shown.push((
            layer.look(&animation).map(|frame| frame.sprite.image),
            layer.text_look(&text).map(str::to_string),
        ));
    }
    assert_eq!(
        shown[..2],
        [(None, None), (None, None)],
        "nothing before the layer's start"
    );
    assert_eq!(
        shown[2],
        (Some(0), Some("B".to_string())),
        "both from its start, the animation from its first frame"
    );
    assert_eq!(
        shown[3..6]
            .iter()
            .map(|(_, written)| written.as_deref())
            .collect::<Vec<_>>(),
        [Some("B"), Some("Bo"), Some("Bo")]
    );
    assert!(shown[3..6].iter().all(|(frame, _)| frame.is_some()), "{shown:?}");
    assert_eq!(shown[6], (None, None), "neither from its end");
}
