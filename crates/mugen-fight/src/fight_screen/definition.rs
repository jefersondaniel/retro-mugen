//! [`FightScreenDefinition`]: the parts of `fight.def` the fight screen uses.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementPicture, ElementType};
use mugen_fonts::{FontReference, FontSelection, FONT_COUNT};
use mugen_sounds::SoundId;
use mugen_sprites::SpriteId;
use mugen_text::{TextFile, TextSection, ValueSource};

use super::layout::read_teammates;
use super::power_bar::SOUNDED_LEVELS;
use super::win_icon::read_icons_shown;
use super::{
    FightScreenCombo, FightScreenLayout, FightScreenRound, FightScreenTeammates, FightScreenTime, FightScreenWinIcons,
    LayoutParts, PowerBar, WinIconPlaces,
};
use crate::{Teams, SIDE_COUNT};

/// The language a `fight.def` is read in when none is given: `mugen.cfg`'s default.
const DEFAULT_LANGUAGE: &str = "en";

/// The `localcoord` width of a motif that doesn't say.
const DEFAULT_LOCAL_WIDTH: u32 = 320;

/// What each side's keys start with.
const SIDE_KEYS: [&str; SIDE_COUNT] = ["p1", "p2"];

/// The files `fight.def`'s `[Files]` section names, as written there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FightScreenFiles {
    pub sprite_file: String,
    /// `snd`: the fight screen's own sounds.
    pub sound_file: Option<String>,
    /// `common.snd`: the sounds a state names with an `F` in front, and hits play.
    pub common_sound_file: Option<String>,
    pub fonts: [Option<FontReference>; FONT_COUNT],
    /// `fightfx.sff` and `fightfx.air`: the sparks hits show, and other effects of the fight's.
    pub effects_sprite_file: Option<String>,
    pub effects_animation_file: Option<String>,
}

/// `fight.def`.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenDefinition {
    /// Where the file is, from the content folder.
    pub path: String,
    pub files: FightScreenFiles,
    /// `[Lifebar]`, `[Face]` and `[Name]`.
    ///
    /// Each layout is boxed: a fight shows one or two of the three, and inline they would set
    /// the rest of the definition, which every tick reads, kilobytes apart, over more pages
    /// than it needs on the slowest targets, where a tick's data starts out of the caches.
    pub single: Box<LayoutParts>,
    /// `[Simul Lifebar]`, `[Simul Face]` and `[Simul Name]`.
    pub simul: Box<LayoutParts>,
    /// `[Turns Lifebar]`, `[Turns Face]` and `[Turns Name]`.
    pub turns: Box<LayoutParts>,
    /// `[Turns Face] pN.teammate`: each side's row of teammates, when it fights in turns.
    pub teammates: [FightScreenTeammates; SIDE_COUNT],
    /// `[Powerbar]`, which every layout shows: there is no Simul or Turns one.
    pub power_bars: [PowerBar; SIDE_COUNT],
    /// `[Powerbar] levelN.snd`: what plays when a player's power reaches level N, from the
    /// fight's sounds. There is none for 0.
    pub power_level_sounds: [Option<SoundId>; SOUNDED_LEVELS],
    pub combos: [FightScreenCombo; SIDE_COUNT],
    pub time: FightScreenTime,
    /// `[Round]`: how rounds go and what they announce.
    pub round: FightScreenRound,
    pub win_icons: [FightScreenWinIcons; SIDE_COUNT],
    /// `useiconupto`: past this many wins, a side shows its count instead of icons.
    pub win_icons_shown: i32,
    /// Every `[Begin Action]` in the file.
    pub animations: AnimationFile,
    /// The actions of `fightfx.air`, which whoever reads the fight's files puts here: the
    /// sparks of hits.
    pub effects: AnimationFile,
    /// `[FightFx] scale`: what the effects are drawn at, in units of `local_width`.
    pub effects_scale: f32,
    /// How wide the coordinates it is written in are: its motif's `localcoord`, which whoever
    /// reads the fight's files puts here.
    pub local_width: u32,
}

impl FightScreenFiles {
    fn from_section(files: &TextSection) -> Self {
        let file = |key: &str| files.text(key).map(str::to_string);
        Self {
            sprite_file: file("sff").unwrap_or_default(),
            sound_file: file("snd"),
            common_sound_file: file("common.snd"),
            fonts: FontReference::read_all(files),
            effects_sprite_file: file("fightfx.sff"),
            effects_animation_file: file("fightfx.air"),
        }
    }
}

impl FightScreenDefinition {
    /// Reads a `fight.def` in English, `mugen.cfg`'s default language.
    pub fn from_text(path: &str, text: &TextFile) -> Self {
        Self::from_localized_text(path, text, DEFAULT_LANGUAGE)
    }

    /// Reads a `fight.def`, each section as `[<language>.<name>]` when the file has that one,
    /// which replaces the whole plain section.
    pub fn from_localized_text(path: &str, text: &TextFile, language: &str) -> Self {
        let section = |name: &str| text.localized_section_or_empty(name, language);
        let power = section("Powerbar");
        let win_icons = section("WinIcon");
        Self {
            path: path.to_string(),
            files: FightScreenFiles::from_section(section("Files")),
            single: Box::new(LayoutParts::from_text(text, language, FightScreenLayout::Single)),
            simul: Box::new(LayoutParts::from_text(text, language, FightScreenLayout::Simul)),
            turns: Box::new(LayoutParts::from_text(text, language, FightScreenLayout::Turns)),
            teammates: read_teammates(text, language),
            power_bars: SIDE_KEYS.map(|side| PowerBar::from_section(power, side)),
            power_level_sounds: std::array::from_fn(|level| {
                power
                    .get::<SoundId>(&format!("level{level}.snd"))
                    .filter(|sound| level > 0 && sound.group >= 0)
            }),
            combos: FightScreenCombo::read_both(section("Combo")),
            time: FightScreenTime::from_section(section("Time")),
            round: FightScreenRound::from_section(section("Round")),
            win_icons: SIDE_KEYS.map(|side| FightScreenWinIcons::from_section(win_icons, side)),
            win_icons_shown: read_icons_shown(win_icons),
            animations: AnimationFile::from_text(text),
            effects: AnimationFile::default(),
            effects_scale: section("FightFx").get_or("scale", 1.0),
            local_width: DEFAULT_LOCAL_WIDTH,
        }
    }

    /// What `layout` holds.
    pub fn layout(&self, layout: FightScreenLayout) -> &LayoutParts {
        match layout {
            FightScreenLayout::Single => &self.single,
            FightScreenLayout::Simul => &self.simul,
            FightScreenLayout::Turns => &self.turns,
        }
    }

    /// The sprites of a character whose actions are `animations` that it shows as portraits,
    /// each once, for loading before the fight: every layout's `pN.face` of the players it
    /// shows, each frame of one given as an action of the character's, or the sprite written
    /// beside an action the character lacks, as any element shows it
    /// ([`ElementDefinition::picture_in`]), and each side's `teammate.face`, which shows only as
    /// a sprite.
    pub fn portrait_sprites(&self, animations: &AnimationFile) -> Vec<SpriteId> {
        let mut sprites = Vec::new();
        let mut add = |sprite: SpriteId| {
            if !sprites.contains(&sprite) {
                sprites.push(sprite);
            }
        };
        for layout in FightScreenLayout::ALL {
            let shown = layout.players_shown();
            for face in &self.layout(layout).faces[..shown] {
                match face.portrait.picture_in(animations) {
                    ElementPicture::Still(sprite) => add(sprite),
                    ElementPicture::Action(animation) => animation.sprites().for_each(&mut add),
                    // An action the character lacks, with no sprite beside it, shows nothing.
                    ElementPicture::Nothing | ElementPicture::Text => {}
                }
            }
        }
        for row in &self.teammates {
            if let ElementType::Static(sprite) = row.face.element_type {
                add(sprite);
            }
        }
        sprites
    }

    /// Whether an element the fight screen draws is written with font `number`, so it needs
    /// loading.
    pub fn uses_font(&self, number: usize) -> bool {
        self.fonts()
            .any(|selection| usize::try_from(selection.font) == Ok(number))
    }

    fn fonts(&self) -> impl Iterator<Item = FontSelection> + '_ {
        self.elements_of(DrawnParts::every())
            .filter_map(ElementDefinition::font)
    }

    /// Every element the fight screen can draw in a fight of `teams`, of any kind: each side's
    /// own players' parts, in its own layout. Portraits are left out: they draw only their
    /// characters' sprites.
    pub fn elements_in(&self, teams: &Teams) -> impl Iterator<Item = &ElementDefinition> {
        let icon_places = teams
            .wins_needed(self.round.match_wins)
            .map(|wins_needed| WinIconPlaces::most(wins_needed, self.win_icons_shown));
        self.elements_of(DrawnParts::in_fight(teams, icon_places))
    }

    /// The elements of `drawn`, and those every fight shows. Follows Ikemen-GO: a power bar draws
    /// its `mid`, as a life bar does.
    fn elements_of(&self, drawn: DrawnParts) -> impl Iterator<Item = &ElementDefinition> {
        let DrawnParts {
            players,
            teammates,
            win_icons,
            win,
            win_two,
        } = drawn;
        let players = players.into_iter().flat_map(|(layout, player)| {
            let parts = self.layout(layout);
            let name = &parts.names[player];
            parts.life_bars[player]
                .bar
                .elements()
                .chain(parts.faces[player].backgrounds.iter())
                .chain([&name.background, &name.name])
        });
        let teammates = self
            .teammates
            .iter()
            .zip(teammates)
            .filter(|(_, drawn)| *drawn)
            .flat_map(|(row, _)| row.backgrounds.iter().chain([&row.knocked_out]));
        let power_bars = self
            .power_bars
            .iter()
            .flat_map(|power| power.bar.elements().chain([&power.counter]));
        let combos = self.combos.iter().flat_map(|combo| [&combo.counter, &combo.text]);
        let time = [&self.time.background, &self.time.counter];
        let win_icons = self.win_icons.iter().zip(win_icons).flat_map(|(icons, drawn)| {
            let places = [&icons.background, &icons.perfect]
                .into_iter()
                .chain(icons.icons.iter());
            places.filter(move |_| drawn).chain([&icons.counter])
        });
        let wins = [(&self.round.win, win), (&self.round.win_two, win_two)];
        let wins = wins.into_iter().filter(|(_, drawn)| *drawn);
        players
            .chain(teammates)
            .chain(power_bars)
            .chain(combos)
            .chain(time)
            .chain(win_icons)
            .chain(self.round.elements_but_wins())
            .chain(wins.map(|(announcement, _)| &announcement.element))
    }
}

/// The parts of a fight screen that not every fight shows, as one shows them.
struct DrawnParts {
    /// The players whose life bars, faces and names are drawn, each by layout and index from `p1`.
    players: Vec<(FightScreenLayout, usize)>,
    /// Whether each side's row of teammates is drawn.
    teammates: [bool; SIDE_COUNT],
    /// Whether each side has places for the icons of its wins. Its counter is drawn without.
    win_icons: [bool; SIDE_COUNT],
    /// Whether a side can win alone, which `win` tells.
    win: bool,
    /// Whether a side can win with a partner, which `win2` tells.
    win_two: bool,
}

impl DrawnParts {
    /// All of them.
    fn every() -> Self {
        Self {
            players: FightScreenLayout::ALL
                .into_iter()
                .flat_map(|layout| (0..layout.players_shown()).map(move |player| (layout, player)))
                .collect(),
            teammates: [true; SIDE_COUNT],
            win_icons: [true; SIDE_COUNT],
            win: true,
            win_two: true,
        }
    }

    /// Those of a fight of `teams`, with room for `icon_places` icons of wins on each side.
    fn in_fight(teams: &Teams, icon_places: [i32; SIDE_COUNT]) -> Self {
        let layouts = FightScreenLayout::of_each_side(teams);
        let wins_together = |side: usize| teams.count_on(side) > 1;
        Self {
            players: teams
                .roots()
                .iter()
                .map(|root| (layouts[root.side], root.player_number - 1))
                .collect(),
            teammates: layouts.map(|layout| layout == FightScreenLayout::Turns),
            win_icons: icon_places.map(|places| places > 0),
            win: !(0..SIDE_COUNT).all(wins_together),
            win_two: (0..SIDE_COUNT).any(wins_together),
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_geometry::{IVec2, Vec2};

    use super::*;

    const FIGHT: &str = "\
[Files]
sff = fight.sff
font1 = enter.def
font2 = num.def
font4 = small.def
[Lifebar]
p1.pos = 590,40
p1.range.x = -6,-433
p2.pos = 690,40
p2.front.layerno = 2
[Powerbar]
p1.counter.font = 4,0,0
p2.counter.font = 4,0,0
[Face]
p2.pos = 1260,20
[Time]
pos = 642,84
counter.font = 2,0,0
[Round]
KO.font = 5,0
[Begin Action 10]
10,0, 0,0, 1
";

    #[test]
    fn a_fight_draws_its_own_players_parts_and_wins_only() {
        use crate::{Controller, RootPlayer};
        let parts = |section: &str, players: std::ops::RangeInclusive<usize>, action: usize| {
            let keys = players.map(|player| format!("p{player}.bg0.anim = {}\n", action + player));
            format!("[{section}]\n{}", keys.collect::<String>())
        };
        let text = format!(
            "{}{}[Round]\nwin.anim = 91\nwin2.anim = 92\n",
            parts("Lifebar", 1..=2, 10),
            parts("Simul Lifebar", 1..=4, 20)
        );
        let definition = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text));
        let actions = |teams: &Teams| {
            let mut actions: Vec<i32> = definition
                .elements_in(teams)
                .filter_map(|element| match element.element_type {
                    ElementType::Animation(action) => Some(action),
                    _ => None,
                })
                .collect();
            actions.sort_unstable();
            actions
        };
        assert_eq!(actions(&Teams::versus()), [11, 12, 91]);
        let against_two = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::alone_on(1),
            RootPlayer::partner_on(1, 2, Controller::Person { input: 1 }),
        ]);
        assert_eq!(actions(&against_two), [11, 22, 24, 91, 92]);
    }

    #[test]
    fn the_language_picks_each_whole_section() {
        let text = TextFile::parse(
            "[Files]\nsff = fight.sff\nsnd = fight.snd\n[ja.Files]\nsff = ja.sff\n\
             [Time]\nframespercount = 60\ncounter.font = 2,0,0\n[ja.Time]\nframespercount = 30\n\
             [Round]\nmatch.wins = 2\n[Face]\np1.pos = 1,2\n[ja.Face]\np1.pos = 3,4\n\
             [Simul Face]\np1.pos = 5,6\n[ja.Turns Face]\np1.pos = 7,8\n",
        );
        let japanese = FightScreenDefinition::from_localized_text("data/fight.def", &text, "ja");
        assert_eq!(japanese.time.frames_per_count, 30);
        assert_eq!(japanese.time.counter.font(), None, "the whole [Time] is replaced");
        assert_eq!(japanese.files.sprite_file, "ja.sff");
        assert_eq!(japanese.files.sound_file, None);
        assert_eq!(
            japanese.round,
            FightScreenDefinition::from_text("data/fight.def", &text).round
        );
        let position = |definition: &FightScreenDefinition, layout| definition.layout(layout).faces[0].position;
        assert_eq!(position(&japanese, FightScreenLayout::Single), IVec2::new(3, 4));
        assert_eq!(position(&japanese, FightScreenLayout::Simul), IVec2::new(5, 6));
        assert_eq!(position(&japanese, FightScreenLayout::Turns), IVec2::new(7, 8));

        let english = FightScreenDefinition::from_text("data/fight.def", &text);
        assert_eq!(english.time.frames_per_count, 60);
        assert_eq!(english.files.sprite_file, "fight.sff");
        assert_eq!(position(&english, FightScreenLayout::Single), IVec2::new(1, 2));
        assert_eq!(
            position(&english, FightScreenLayout::Turns),
            IVec2::new(1, 2),
            "no plain [Turns Face]: the plain [Face]"
        );
    }

    #[test]
    fn localized_rounds_and_team_sections_falling_back_to_the_localized_face() {
        let text = TextFile::parse(
            "[Round]\nmatch.wins = 2\nmatch.maxdrawgames = 7\n[ja.Round]\nmatch.wins = 3\n\
             [Face]\np1.pos = 1,2\np1.teammate.pos = 10,20\n\
             [ja.Face]\np1.pos = 3,4\np1.teammate.pos = 30,40\n",
        );
        let japanese = FightScreenDefinition::from_localized_text("data/fight.def", &text, "ja");
        assert_eq!(japanese.round.match_wins, 3);
        let plain = FightScreenDefinition::from_text("data/fight.def", &TextFile::default());
        assert_eq!(
            japanese.round.max_draw_games, plain.round.max_draw_games,
            "the plain [Round]'s value doesn't leak in"
        );
        for layout in [FightScreenLayout::Simul, FightScreenLayout::Turns] {
            assert_eq!(
                japanese.layout(layout).faces[0].position,
                IVec2::new(3, 4),
                "{layout:?}"
            );
        }
        assert_eq!(
            japanese.teammates[0].position,
            IVec2::new(30, 40),
            "no team face sections at all: the localized [Face]"
        );
    }

    #[test]
    fn lists_each_portrait_sprite_once() {
        let text = "[Face]\np1.face.spr = 9000,0\np2.face.spr = 9000,0\n\
                    [Simul Face]\np1.face.spr = 9000,0\np3.face.spr = 9000,1\n\
                    [Turns Face]\np1.face.anim = 10\np2.teammate.face.spr = 9000,2\n";
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(text));
        assert_eq!(
            read.portrait_sprites(&AnimationFile::default()),
            [SpriteId::new(9000, 0), SpriteId::new(9000, 1), SpriteId::new(9000, 2)],
            "an action the character lacks shows nothing"
        );
    }

    #[test]
    fn a_root_portrait_action_shows_the_characters_pictures_and_a_teammates_none() {
        let text = "[Face]\np1.face.anim = 10\np2.face.spr = 9000,0\n\
                    [Turns Face]\np1.teammate.face.anim = 10\n";
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(text));
        let character = AnimationFile::from_text(&TextFile::parse(
            "[Begin Action 10]\n9000,1, 0,0, 3\n9000,2, 0,0, 3\n9000,1, 0,0, 3\n",
        ));
        assert_eq!(
            read.portrait_sprites(&character),
            [SpriteId::new(9000, 1), SpriteId::new(9000, 2), SpriteId::new(9000, 0)],
            "the action's frames, each once, from the character's own actions"
        );
    }

    #[test]
    fn a_root_portrait_action_the_character_lacks_shows_the_sprite_written_beside_it() {
        let text = "[Face]\np1.face.anim = 10\np1.face.spr = 9000,3\np2.face.anim = 10\n";
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(text));
        assert_eq!(
            read.portrait_sprites(&AnimationFile::default()),
            [SpriteId::new(9000, 3)],
            "the sprite beside an action the character lacks; nothing without one"
        );
        let character = AnimationFile::from_text(&TextFile::parse("[Begin Action 10]\n9000,1, 0,0, 3\n"));
        assert_eq!(
            read.portrait_sprites(&character),
            [SpriteId::new(9000, 1)],
            "the action, when the character has it"
        );
    }

    #[test]
    fn reads_each_sides_parts() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(FIGHT));
        assert_eq!(read.files.sprite_file, "fight.sff");
        assert_eq!(read.single.life_bars[0].bar.position, IVec2::new(590, 40));
        assert_eq!(read.single.life_bars[0].bar.range, IVec2::new(-6, -433));
        assert_eq!(read.single.life_bars[1].bar.front.layer, 2);
        assert_eq!(read.single.faces[1].position, IVec2::new(1260, 20));
        assert_eq!(read.time.frames_per_count, 60);
        assert!(read.animations.get(10).is_some());
    }

    const TEAM_LAYOUTS: &str = "\
[Lifebar]
p1.pos = 590,40
[Face]
p1.pos = 20,20
p2.pos = 1260,20
[Name]
p1.pos = 142,35
[Simul Lifebar]
p3.pos = 590,49
p4.pos = 690,49
p4.front.scale = 1,0.5
[Turns Lifebar]
p2.pos = 700,40
[Simul Face]
p3.pos = 144,80
p4.face.scale = 0.4,0.4
[Turns Face]
p1.pos = 30,20
p2.teammate.pos = 1136,80
p2.teammate.spacing = -50,0
p2.teammate.ko.anim = 72
[Simul Name]
p3.pos = 200,85
p3.name.font = 6,0,1
[Turns Name]
p1.pos = 150,35
p3.name.font = 7,0,1
";

    #[test]
    fn reads_every_layout_with_its_third_and_fourth_players() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(TEAM_LAYOUTS));
        assert_eq!(read.simul.life_bars[2].bar.position, IVec2::new(590, 49));
        assert_eq!(read.simul.life_bars[3].bar.front.scale, Vec2::new(1.0, 0.5));
        assert_eq!(read.turns.life_bars[1].bar.position, IVec2::new(700, 40));
        assert_eq!(read.simul.faces[2].position, IVec2::new(144, 80));
        assert_eq!(read.simul.faces[3].portrait.scale, Vec2::splat(0.4));
        assert_eq!(read.turns.faces[0].position, IVec2::new(30, 20));
        assert_eq!(read.simul.names[2].position, IVec2::new(200, 85));
        assert_eq!(read.turns.names[0].position, IVec2::new(150, 35));
        assert_eq!(read.layout(FightScreenLayout::Simul), &*read.simul);
    }

    #[test]
    fn reads_each_sides_row_of_teammates() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(TEAM_LAYOUTS));
        let row = &read.teammates[1];
        assert_eq!(row.position, IVec2::new(1136, 80));
        assert_eq!(row.spacing, IVec2::new(-50, 0));
        assert!(row.knocked_out.draws_something());
        assert!(!read.teammates[0].knocked_out.draws_something());
    }

    #[test]
    fn a_missing_team_section_is_read_from_the_plain_one() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(TEAM_LAYOUTS));
        assert_eq!(read.turns.faces[1].position, IVec2::ZERO, "[Turns Face] is there");
        let plain = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(FIGHT));
        assert_eq!(plain.simul, plain.single);
        assert_eq!(plain.turns.faces[1].position, IVec2::new(1260, 20));
        assert_eq!(plain.turns.life_bars[0].bar.position, IVec2::new(590, 40));
    }

    #[test]
    fn a_combo_loads_the_fonts_its_parts_are_written_with_and_no_other() {
        let used = |keys: &str| -> Vec<usize> {
            let text = TextFile::parse(&format!("[Combo]\nteam1.pos = 10,80\nteam1.text.font = 1,0\n{keys}"));
            let read = FightScreenDefinition::from_text("data/fight.def", &text);
            (0..FONT_COUNT).filter(|number| read.uses_font(*number)).collect()
        };
        assert_eq!(used("team1.counter.font = 2,0\n"), [1, 2]);
        assert_eq!(used("team1.counter.spr = 3,0\n"), [1], "a sprite's group is no font");
        assert_eq!(used("team1.counter.anim = 5\n"), [1], "nor is an action's number");
        assert_eq!(used(""), [1], "a counter not given needs none");
    }

    #[test]
    fn only_the_names_drawn_load_their_fonts() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(TEAM_LAYOUTS));
        assert!(read.uses_font(6), "Simul draws p3");
        assert!(!read.uses_font(7), "Turns reads p3 and draws only p1 and p2");
    }

    #[test]
    fn only_the_fonts_it_draws_with_are_needed() {
        let read = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(FIGHT));
        assert!(read.uses_font(2));
        assert!(read.uses_font(4));
        assert!(read.uses_font(5), "announcements draw with theirs");
        assert!(!read.uses_font(1), "named, but nothing draws with it");
    }

    #[test]
    fn a_font_only_a_background_or_an_icon_writes_with_is_needed() {
        let only = |section: &str, key: &str| {
            let text = format!("[Files]\nfont7 = special.def\n[{section}]\n{key}.font = 7,0,0\n{key}.text = READY\n");
            FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text)).uses_font(7)
        };
        assert!(only("Time", "bg"));
        assert!(only("Lifebar", "p1.bg0"));
        assert!(only("Lifebar", "p2.front"));
        assert!(only("Powerbar", "p1.bg1"));
        assert!(only("Powerbar", "p2.front"));
        assert!(only("Powerbar", "p1.mid"), "a power bar draws its mid");
        assert!(only("Face", "p2.bg0"));
        assert!(only("Face", "p2.bg"), "the old bg is an element of its own, as bg0 is");
        assert!(only("Name", "p1.bg"));
        assert!(only("Simul Lifebar", "p4.bg2"));
        assert!(only("Turns Face", "p1.teammate.ko"));
        assert!(only("WinIcon", "p2.perfect"));
        assert!(only("WinIcon", "p1.n"));
        assert!(only("WinIcon", "p1.bg0"));
        assert!(!only("Turns Lifebar", "p3.bg0"), "Turns draws only p1 and p2");
        assert!(!only("Time", "unknown"), "nothing reads it");
    }
}
