use mugen_animations::AnimationFile;
use mugen_backgrounds::BackgroundDefinition;
use mugen_geometry::{IVec2, Vec2};
use mugen_input::{ButtonSet, PlayerButton, TickInput};
use mugen_sounds::SoundId;
use mugen_sprites::Color;
use mugen_text::TextFile;

use super::*;

const SOURCE: &str = "\
[Title Info]
fadein.time = 2
fadeout.time = 3
menu.pos = 160, 100
menu.item.font = 3,0,0
menu.item.active.font = 3,5,0, 224,240,240
menu.item.spacing = 0, 10
menu.itemname.arcade = \"ARCADE\"
menu.itemname.versus = \"\"
menu.itemname.teamarcade =
menu.window.visibleitems = 3
menu.window.margins.y = 5, 4
cursor.move.snd = 100,0
cursor.done.snd = 100,1
[TitleBGdef]
[TitleBG 1]
type = normal
spriteno = 0,0
";

/// How tall the motif is, in its own pixels, which the line along the bottom is laid out in.
const MOTIF_HEIGHT: u32 = 240;

struct Screen {
    definition: TitleScreenDefinition,
    background: BackgroundDefinition,
    animations: AnimationFile,
    state: TitleScreenState,
    input: TickInput,
}

impl Screen {
    fn new() -> Self {
        let text = TextFile::parse(SOURCE);
        let definition = TitleScreenDefinition::from_text(&text, "en");
        let background = BackgroundDefinition::from_text(&text, "TitleBG", "en", mugen_geometry::Size::new(320, 240));
        let state = TitleScreenState::new(&definition, &background, MainMenuOption::Arcade);
        Self {
            definition,
            background,
            animations: AnimationFile::default(),
            state,
            input: TickInput::default(),
        }
    }

    fn tick(&mut self, held: &[PlayerButton], exit: bool) -> Vec<TitleScreenEvent> {
        let buttons = held.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        self.input = self.input.next([buttons, ButtonSet::EMPTY], exit);
        self.state
            .tick(&self.definition, &self.background, &self.animations, &self.input)
    }

    fn press(&mut self, button: PlayerButton) -> Vec<TitleScreenEvent> {
        let events = self.tick(&[button], false);
        self.tick(&[], false);
        events
    }
}

const MOVE_SOUND: SoundId = SoundId::new(100, 0);
const DONE_SOUND: SoundId = SoundId::new(100, 1);

#[test]
fn reads_menu_items_fonts_and_sounds() {
    let screen = Screen::new();
    let menu = &screen.definition.menu;
    let names: Vec<(MainMenuOption, &str)> = menu.items.iter().map(|item| (item.kind, item.name.as_str())).collect();
    assert_eq!(names[0], (MainMenuOption::Arcade, "ARCADE"));
    assert_eq!(
        names[1],
        (MainMenuOption::TeamVersus, "TEAM VS"),
        "an empty name hides versus and team arcade, and a missing one takes its default"
    );
    assert_eq!(names.last(), Some(&(MainMenuOption::Exit, "EXIT")));
    assert_eq!(names.len(), MainMenuOption::ALL.len() - 2);
    assert_eq!((menu.item_font.font, menu.item_font.bank), (3, 0));
    assert_eq!((menu.active_item_font.font, menu.active_item_font.bank), (3, 5));
    assert_eq!(screen.definition.cursor_move_sound, Some(MOVE_SOUND));
    assert_eq!(screen.definition.cursor_done_sound, Some(DONE_SOUND));
    assert_eq!(
        screen.definition.cancel_sound,
        Some(SoundId::new(100, 2)),
        "missing, the default"
    );
    assert_eq!(menu.box_cursor, Some(BoxCursor::DEFAULT), "missing corners");
    assert_eq!(BoxCursor::DEFAULT.top_left, IVec2::new(-40, -10));
    assert_eq!(BoxCursor::DEFAULT.bottom_right, IVec2::new(39, 2));
}

#[test]
fn moving_wraps_and_plays_the_move_sound_and_a_held_direction_repeats() {
    let mut screen = Screen::new();
    screen.settle();
    let last = screen.definition.menu.items.len() - 1;
    let events = screen.press(PlayerButton::Up);
    assert_eq!(screen.state.selected, last, "from the first item to the last");
    assert_eq!(events, [TitleScreenEvent::PlaySound(MOVE_SOUND)]);
    screen.press(PlayerButton::Right);
    assert_eq!(screen.state.selected, 0, "Right moves on, round to the first");
    let moves = (0..31)
        .flat_map(|_| screen.tick(&[PlayerButton::Down], false))
        .filter(|event| *event == TitleScreenEvent::PlaySound(MOVE_SOUND))
        .count();
    assert_eq!(moves, 2, "a press, then a repeat once held 30 ticks more");
    assert_eq!(screen.state.selected, 2);
}

#[test]
fn scroll_keeps_the_selection_visible() {
    let mut screen = Screen::new();
    screen.settle();
    for _ in 0..4 {
        screen.press(PlayerButton::Down);
    }
    for _ in 0..20 {
        screen.tick(&[], false);
    }
    // Item 4 is on the last of three visible rows.
    assert_eq!(screen.state.scroll, 20);
    assert_eq!(
        screen.state.item_position(&screen.definition, 4),
        Vec2::new(160.0, 120.0)
    );
    assert_eq!(
        screen.state.menu_window(&screen.definition),
        MenuWindow {
            top: 95.0,
            bottom: 124.0
        }
    );
}

#[test]
fn choosing_fades_out_then_finishes() {
    let mut screen = Screen::new();
    screen.settle();
    let events = screen.tick(&[PlayerButton::Start], false);
    assert_eq!(
        events,
        [
            TitleScreenEvent::PlaySound(DONE_SOUND),
            TitleScreenEvent::Chosen(MainMenuOption::Arcade)
        ]
    );
    assert!(screen.state.is_leaving() && !screen.state.is_waiting());
    let mut levels = vec![screen.state.fade_level()];
    for _ in 0..2 {
        assert!(screen.tick(&[], false).is_empty());
        levels.push(screen.state.fade_level());
    }
    assert_eq!(
        levels,
        [crate::UNFADED_LEVEL, 171, 86],
        "the three frames of the fade-out"
    );
    assert_eq!(
        screen.tick(&[], false),
        [TitleScreenEvent::Finished {
            item: MainMenuOption::Arcade,
            player: 0
        }]
    );
}

#[test]
fn the_player_who_chose_is_remembered() {
    let mut screen = Screen::new();
    screen.settle();
    let second = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::B)];
    screen.input = screen.input.next(second, false);
    screen.state.tick(
        &screen.definition,
        &screen.background,
        &screen.animations,
        &screen.input,
    );
    let events: Vec<_> = (0..3).flat_map(|_| screen.tick(&[], false)).collect();
    assert_eq!(
        events.last(),
        Some(&TitleScreenEvent::Finished {
            item: MainMenuOption::Arcade,
            player: 1
        })
    );
}

#[test]
fn escape_leaves_the_game_at_once_and_silently() {
    let mut screen = Screen::new();
    screen.settle();
    assert_eq!(
        screen.tick(&[], true),
        [TitleScreenEvent::Finished {
            item: MainMenuOption::Exit,
            player: 0
        }]
    );
}

#[test]
fn escape_cuts_a_fade_out_short_and_only_ends_a_fade_in() {
    let mut screen = Screen::new();
    assert!(screen.tick(&[], true).is_empty(), "Esc during the fade-in");
    assert_eq!(screen.state.fade_level(), crate::UNFADED_LEVEL, "which it ends");
    assert!(!screen.state.is_leaving());
    screen.settle();
    screen.press(PlayerButton::A);
    assert!(screen.state.is_leaving());
    assert_eq!(
        screen.tick(&[], true),
        [TitleScreenEvent::Finished {
            item: MainMenuOption::Arcade,
            player: 0
        }],
        "Esc ends the fade-out at once"
    );
}

#[test]
fn the_menu_takes_nothing_while_the_title_fades_in_and_esc_ends_the_fade() {
    let text = TextFile::parse(&SOURCE.replace("fadein.time = 2", "fadein.time = 10"));
    let mut screen = Screen::new();
    screen.definition = TitleScreenDefinition::from_text(&text, "en");
    screen.state = TitleScreenState::new(&screen.definition, &screen.background, MainMenuOption::Arcade);
    screen.tick(&[], false);
    assert!(screen.press(PlayerButton::Down).is_empty(), "no move");
    assert!(screen.press(PlayerButton::A).is_empty(), "no choice");
    screen.press_f1();
    assert_eq!(screen.state.selected, 0);
    assert!(!screen.state.is_leaving());
    assert!(!screen.state.shows_information_box(), "no information box");
    assert!(screen.state.fade_level() < crate::UNFADED_LEVEL, "still fading in");
    assert!(screen.tick(&[], true).is_empty(), "Esc");
    assert_eq!(screen.state.fade_level(), crate::UNFADED_LEVEL, "ends the fade-in");
    assert!(!screen.state.is_leaving(), "and nothing else");
    assert_eq!(
        screen.press(PlayerButton::A),
        [
            TitleScreenEvent::PlaySound(DONE_SOUND),
            TitleScreenEvent::Chosen(MainMenuOption::Arcade)
        ],
        "the same press once the fade has ended chooses"
    );
}

#[test]
fn a_pads_east_ends_the_fades_too() {
    let text = TextFile::parse(&SOURCE.replace("fadein.time = 2", "fadein.time = 10"));
    let mut screen = Screen::new();
    screen.definition = TitleScreenDefinition::from_text(&text, "en");
    screen.state = TitleScreenState::new(&screen.definition, &screen.background, MainMenuOption::Arcade);
    screen.tick(&[], false);
    let east = mugen_input::FrameInput {
        menu_back_held: true,
        ..mugen_input::FrameInput::NONE
    };
    screen.input = screen.input.next_frame(east);
    let events = screen.state.tick(
        &screen.definition,
        &screen.background,
        &screen.animations,
        &screen.input,
    );
    assert!(events.is_empty());
    assert_eq!(screen.state.fade_level(), crate::UNFADED_LEVEL);
    assert!(!screen.state.is_leaving(), "the game goes on");
    screen.tick(&[], false);
    screen.press(PlayerButton::A);
    screen.input = screen.input.next_frame(east);
    let events = screen.state.tick(
        &screen.definition,
        &screen.background,
        &screen.animations,
        &screen.input,
    );
    assert_eq!(
        events,
        [TitleScreenEvent::Finished {
            item: MainMenuOption::Arcade,
            player: 0
        }],
        "the choice comes at once"
    );
}

#[test]
fn box_cursor_hides_during_the_fade_in_and_pulses() {
    let mut screen = Screen::new();
    for _ in 0..2 {
        screen.tick(&[], false);
        assert_eq!(screen.state.box_cursor_look(&screen.definition), None);
    }
    screen.tick(&[], false);
    let look = screen
        .state
        .box_cursor_look(&screen.definition)
        .expect("shown once the fade-in has ended");
    assert_eq!(look.color, BoxCursor::glow_color(3));
    assert_eq!(look.anchor, Vec2::new(160.0, 100.0), "on the first item's row");
}

#[test]
fn box_cursor_colour_follows_the_pulse_over_time() {
    let mut screen = Screen::new();
    let mut colors = Vec::new();
    for _ in 0..35 {
        screen.tick(&[], false);
        colors.push(screen.state.box_cursor_color());
    }
    assert_eq!(colors[4], Color::new(47, 47, 47), "the frame of the fifth tick");
    assert_eq!(colors[34], colors[4], "a cycle of 30 ticks");
    assert_eq!(colors[14], Color::new(30, 30, 30), "half way round, the middle");
}

#[test]
fn an_item_name_keeps_its_backslashes_but_breaks_its_line_at_a_written_line_break() {
    let read = |value: &str| {
        let text = TextFile::parse(&format!("[Title Info]\nmenu.itemname.arcade = {value}\n"));
        TitleScreenDefinition::from_text(&text, "en").menu.items[0].name.clone()
    };
    assert_eq!(read("\"ONE\\nTWO\""), "ONE\nTWO");
    assert_eq!(read("ONE\\nTWO"), "ONE\nTWO", "unquoted too");
    assert_eq!(read("\"TAB\\tHERE\""), "TAB\\tHERE", "no other escape is read");
    assert_eq!(read("\"SAY \\\"HI\\\"\""), "SAY \\\"HI\\\"");
}

#[test]
fn missing_title_keys_use_the_engine_defaults() {
    let definition = TitleScreenDefinition::from_text(&TextFile::parse("[Title Info]\n"), "en");
    let menu = &definition.menu;
    assert_eq!(menu.position, Vec2::new(159.0, 158.0));
    assert_eq!((menu.spacing_across, menu.spacing), (0, 13));
    assert_eq!(menu.window_margins, MenuMargins::DEFAULT);
    assert_eq!(menu.visible_items, 5);
    assert_eq!(menu.box_cursor, Some(BoxCursor::DEFAULT));
    assert_eq!((definition.fade_in_time, definition.fade_out_time), (10, 10));
    assert_eq!(menu.screen_height, 240.0, "the default local size");
    let names: Vec<&str> = menu.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "ARCADE",
            "VS MODE",
            "TEAM ARCADE",
            "TEAM VS",
            "TEAM CO-OP",
            "SURVIVAL",
            "SURVIVAL CO-OP",
            "TRAINING",
            "WATCH",
            "ONLINE",
            "OPTIONS",
            "EXIT"
        ]
    );
    let no_fades = TitleScreenDefinition::from_text(
        &TextFile::parse("[Title Info]\nfadein.time = 0\nfadeout.time = -3\n"),
        "en",
    );
    assert_eq!((no_fades.fade_in_time, no_fades.fade_out_time), (0, 0), "no fade");
}

#[test]
fn horizontal_spacing_and_a_window_without_margins_follow_the_menu() {
    let text = TextFile::parse(
        "[Info]\nlocalcoord = 640,480\n[Title Info]\nmenu.pos = 100,50\nmenu.item.spacing = 4, 20\n\
         menu.window.margins.y = 0, 0\nmenu.window.visibleitems = 0\n",
    );
    let menu = TitleScreenDefinition::from_text(&text, "en").menu;
    assert_eq!(menu.item_position(2), Vec2::new(108.0, 90.0));
    assert_eq!(
        menu.window(),
        MenuWindow {
            top: 0.0,
            bottom: 480.0
        },
        "the whole screen"
    );
    assert_eq!(
        menu.visible_items,
        menu.items.len() as i32,
        "a count under one shows them all"
    );
}

#[test]
fn partial_title_values_fill_their_missing_parts() {
    let text = TextFile::parse(
        "[Title Info]\nmenu.pos = 100\nmenu.boxcursor.coords = -40,-12\nmenu.window.margins.y = 3\ncursor.move.snd = -1,0\n",
    );
    let definition = TitleScreenDefinition::from_text(&text, "en");
    let menu = &definition.menu;
    assert_eq!(
        menu.position,
        Vec2::new(100.0, 158.0),
        "the missing y keeps its default, as any partial value read with a default does"
    );
    assert_eq!(
        menu.box_cursor,
        Some(BoxCursor {
            top_left: IVec2::new(-40, -12),
            bottom_right: IVec2::ZERO,
        }),
        "the missing corners are 0"
    );
    assert_eq!(
        menu.window_margins,
        MenuMargins { top: 3, bottom: 0 },
        "the missing bottom is 0"
    );
    assert_eq!(definition.cursor_move_sound, None, "a negative group is no sound");
    assert_eq!(definition.cursor_done_sound, Some(DONE_SOUND), "missing, the default");
    let full = TitleScreenDefinition::from_text(
        &TextFile::parse(
            "[Title Info]\nmenu.pos = 100, 40\nmenu.boxcursor.coords = -58,-10,57,2\nmenu.window.margins.y = 6, 7\n",
        ),
        "en",
    );
    assert_eq!(full.menu.position, Vec2::new(100.0, 40.0));
    assert_eq!(
        full.menu.box_cursor,
        Some(BoxCursor {
            top_left: IVec2::new(-58, -10),
            bottom_right: IVec2::new(57, 2),
        })
    );
    assert_eq!(full.menu.window_margins, MenuMargins { top: 6, bottom: 7 });
    let hidden = TitleScreenDefinition::from_text(&TextFile::parse("[Title Info]\nmenu.boxcursor.visible = 0\n"), "en");
    assert_eq!(hidden.menu.box_cursor, None);
}

#[test]
fn long_item_names_are_kept_whole() {
    let long = "A VERY LONG NAME FOR AN ITEM, LONGER THAN ANY MENU WOULD SHOW IN ONE ROW OF ITS WINDOW";
    let text = TextFile::parse(&format!(
        "[Title Info]\nmenu.itemname.arcade = \"{long}\"\nmenu.itemname.versus = {long}\nmenu.itemname.teamarcade = \"\"\n"
    ));
    let menu = TitleScreenDefinition::from_text(&text, "en").menu;
    assert_eq!(menu.items[0].name, long);
    assert_eq!(menu.items[1].name, long, "unquoted");
    assert_eq!(
        (menu.items[2].kind, menu.items[2].name.as_str()),
        (MainMenuOption::TeamVersus, "TEAM VS"),
        "the empty name hides team arcade"
    );
}

#[test]
fn the_menu_look_changes_only_when_the_selection_or_scroll_does() {
    let mut screen = Screen::new();
    for _ in 0..5 {
        screen.tick(&[], false);
    }
    let idle = screen.state.menu_look();
    let cursor_before = screen
        .state
        .box_cursor_look(&screen.definition)
        .expect("shown after the fade-in");
    screen.tick(&[], false);
    assert_eq!(screen.state.menu_look(), idle, "idle ticks leave the items as they are");
    let cursor_after = screen.state.box_cursor_look(&screen.definition).expect("still shown");
    assert_eq!(cursor_after.anchor, cursor_before.anchor);
    // The glow follows the pulse of the screen's ticks, a whole cycle of it.
    assert_eq!(cursor_before.color, BoxCursor::glow_color(5));
    assert_eq!(cursor_after.color, BoxCursor::glow_color(6));
    for tick in 7..7 + super::box_cursor::PULSE_PERIOD {
        screen.tick(&[], false);
        let look = screen.state.box_cursor_look(&screen.definition).expect("still shown");
        assert_eq!(look.color, BoxCursor::glow_color(tick), "tick {tick}");
        assert_eq!(look.anchor, cursor_before.anchor);
    }
    assert_eq!(
        screen.state.menu_look(),
        idle,
        "a whole cycle of the glow leaves the items as they are"
    );

    screen.press(PlayerButton::Down);
    assert_eq!(screen.state.menu_look().selected, idle.selected + 1);
    for _ in 0..20 {
        screen.press(PlayerButton::Down);
    }
    assert_ne!(screen.state.menu_look().scroll, idle.scroll);
}

#[test]
fn the_box_cursor_has_no_look_during_a_fade() {
    let mut screen = Screen::new();
    screen.tick(&[], false);
    assert_eq!(screen.state.box_cursor_look(&screen.definition), None);
    assert_eq!(screen.state.fade().level, 0);
    assert_eq!(screen.state.fade().color, Color::BLACK);
}

impl Screen {
    /// A tick with F1 pressed, then one with nothing.
    fn press_f1(&mut self) {
        let f1 = mugen_input::FrameInput {
            function_keys_held: mugen_input::FunctionKeySet::EMPTY.with(mugen_input::FunctionKey::F1),
            ..mugen_input::FrameInput::NONE
        };
        for frame in [f1, mugen_input::FrameInput::NONE] {
            self.input = self.input.next_frame(frame);
            self.state
                .tick(&self.definition, &self.background, &self.animations, &self.input);
        }
    }

    fn settle(&mut self) {
        for _ in 0..100 {
            self.tick(&[], false);
        }
    }
}

#[test]
fn f1_opens_the_information_box_and_the_next_key_closes_it() {
    let mut screen = Screen::new();
    screen.settle();
    assert!(screen.state.is_waiting());
    assert!(!screen.state.shows_information_box());
    screen.press_f1();
    assert!(!screen.state.is_waiting(), "no demo while it shows");
    assert!(screen.state.shows_information_box());
    assert!(screen.state.menu_look().hidden, "the items hide under it");
    assert_eq!(
        screen.state.box_cursor_look(&screen.definition),
        None,
        "and so does the cursor"
    );
    let footer = screen.state.footer_look(MOTIF_HEIGHT);
    assert_eq!(
        footer,
        FooterLook {
            row: 238,
            hint: FooterHint::Hidden
        },
        "the box says how to close it"
    );
    for _ in 0..50 {
        screen.tick(&[], false);
    }
    assert!(!screen.state.is_waiting(), "it stays");
    let selected = screen.state.selected;
    let events = screen.press(PlayerButton::Down);
    assert_eq!(events, [TitleScreenEvent::PlaySound(MOVE_SOUND)], "the key closes it");
    assert_eq!(screen.state.selected, selected, "and moves nothing");
    assert!(screen.state.is_waiting() && !screen.state.is_leaving());
    assert!(!screen.state.menu_look().hidden, "the items show again");
    assert!(screen.state.box_cursor_look(&screen.definition).is_some());
    assert_eq!(
        screen.state.footer_look(MOTIF_HEIGHT),
        FooterLook {
            row: 238,
            hint: FooterHint::Open
        },
        "on the same row"
    );
    screen.press_f1();
    screen.press(PlayerButton::A);
    assert!(
        !screen.state.is_leaving(),
        "a choose button closes it and chooses nothing"
    );
    screen.press_f1();
    screen.press_f1();
    assert!(screen.state.is_waiting(), "F1 closes it too");
    screen.press(PlayerButton::Down);
    assert_eq!(screen.state.selected, selected + 1, "the menu goes on");
}

/// Where the menu places every item, up by the scroll, and where the box cursor is anchored.
fn placements(screen: &Screen) -> (Vec<Vec2>, Option<Vec2>) {
    let items = (0..screen.definition.menu.items.len())
        .map(|index| screen.state.item_position(&screen.definition, index))
        .collect();
    (items, Some(screen.state.box_cursor_anchor(&screen.definition)))
}

/// Follows Ikemen-GO, whose box draws no menu: while it shows every item and the box cursor
/// hide alike, whatever its place in the menu or the items hidden between them, and none moves.
#[test]
fn the_items_and_the_box_cursor_hide_alike_where_they_are_while_the_information_box_shows() {
    let mut screen = Screen::new();
    screen.settle();
    // Versus and Team Arcade are hidden between Arcade and Team VS.
    let kinds: Vec<MainMenuOption> = screen.definition.menu.items.iter().map(|item| item.kind).collect();
    assert_eq!(&kinds[..2], [MainMenuOption::Arcade, MainMenuOption::TeamVersus]);
    for _ in 0..4 {
        screen.press(PlayerButton::Down);
    }
    screen.settle();
    let scroll = screen.state.scroll;
    assert_ne!(scroll, 0, "scrolled, so the scroll counts");
    let before = placements(&screen);
    let menu = &screen.definition.menu;
    for (index, position) in before.0.iter().enumerate() {
        assert_eq!(*position, menu.item_position(index) - Vec2::new(0.0, scroll as f32));
    }

    screen.press_f1();
    assert_eq!(placements(&screen), before, "nothing moves under the box");
    let hidden = screen.state.menu_look();
    assert!(hidden.hidden);
    assert_eq!(screen.state.box_cursor_look(&screen.definition), None);
    for _ in 0..30 {
        screen.tick(&[], false);
        assert_eq!(screen.state.menu_look(), hidden, "it holds still while the box shows");
        assert_eq!(placements(&screen), before);
    }

    screen.press(PlayerButton::A);
    assert!(!screen.state.menu_look().hidden);
    assert_eq!(
        placements(&screen),
        before,
        "each where the menu places it, up by the scroll"
    );
    let cursor = screen.state.box_cursor_look(&screen.definition).expect("shown again");
    assert_eq!(Some(cursor.anchor), before.1);
}

#[test]
fn a_direction_held_on_after_it_closes_the_information_box_moves_nothing() {
    let mut screen = Screen::new();
    screen.settle();
    let selected = screen.state.selected;
    screen.press_f1();
    let moves = (0..20)
        .flat_map(|_| screen.tick(&[PlayerButton::Down], false))
        .filter(|event| *event == TitleScreenEvent::PlaySound(MOVE_SOUND))
        .count();
    assert_eq!(moves, 1, "only the box's sound as it closes");
    assert!(screen.state.is_waiting(), "the box is closed");
    assert_eq!(screen.state.selected, selected, "held, not pressed again");
    let moves = (0..11)
        .flat_map(|_| screen.tick(&[PlayerButton::Down], false))
        .filter(|event| *event == TitleScreenEvent::PlaySound(MOVE_SOUND))
        .count();
    assert_eq!(moves, 1, "then it repeats 30 ticks after its press");
    assert_eq!(screen.state.selected, selected + 1);
}

#[test]
fn a_direction_held_as_the_title_appears_moves_nothing() {
    let mut screen = Screen::new();
    let down = [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY];
    // Pressed on the screen before.
    screen.input = TickInput::default().next(down, false);
    let selected = screen.state.selected;
    for _ in 0..20 {
        screen.tick(&[PlayerButton::Down], false);
    }
    assert_eq!(screen.state.selected, selected);
}

#[test]
fn esc_with_the_information_box_shown_closes_it_with_the_cancel_sound() {
    let cancel = SoundId::new(100, 2);
    let mut screen = Screen::new();
    screen.definition.cancel_sound = Some(cancel);
    screen.settle();
    screen.press_f1();
    let events = screen.tick(&[], true);
    assert_eq!(events, [TitleScreenEvent::PlaySound(cancel)]);
    screen.tick(&[], false);
    assert!(
        screen.state.is_waiting() && !screen.state.is_leaving(),
        "the game goes on"
    );
}

#[test]
fn a_menu_with_every_item_hidden_does_nothing_but_esc() {
    let hidden: String = MainMenuOption::ALL
        .iter()
        .map(|item| format!("menu.itemname.{} = \"\"\n", item.key()))
        .collect();
    let mut screen = Screen::new();
    screen.definition = TitleScreenDefinition::from_text(&TextFile::parse(&format!("[Title Info]\n{hidden}")), "en");
    screen.state = TitleScreenState::new(&screen.definition, &screen.background, MainMenuOption::Arcade);
    screen.settle();
    assert!(screen.press(PlayerButton::Down).is_empty());
    assert!(screen.press(PlayerButton::A).is_empty());
    assert_eq!(screen.state.box_cursor_look(&screen.definition), None);
    assert_eq!(
        screen.tick(&[], true),
        [TitleScreenEvent::Finished {
            item: MainMenuOption::Exit,
            player: 0
        }]
    );
}
