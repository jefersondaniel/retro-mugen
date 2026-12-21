//! A draw on the engine's real renderer, without a GPU: it is written as it is, whoever fights
//! for either side, as a team in turns goes from member to member and as survival brings members
//! in.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fight::{Announcement, AnnouncementKind, Announcements, FightScreenRound, SIDE_COUNT};
use mugen_fonts::{Font, FontFile, FontSelection, FontVersion2Definition, TextAlignment, Tint};
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_sprites::SpriteId;

use super::{AnnouncementsView, WinNames};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::fight_screen_view::FIGHT_SCREEN_LAYER_COUNT;
use crate::views::tests::sprite_file_of;
use crate::views::text::{MotifFonts, FIGHT_SCREEN_SHIFT};
use crate::views::text_tests::Page;

/// How wide each letter of the font is drawn, to tell one name from another.
const A_WIDTH: f32 = 3.0;
const B_WIDTH: f32 = 1.0;
/// Where the round's announcements are drawn from: inside the screen.
const ANCHOR: IVec2 = IVec2::new(100, 100);
/// How long the draw shows, more than the test runs.
const DRAW_TIME: i32 = 60;

/// A bitmap font with "A" 3 pixels square and "B" 1, as font 1.
fn font() -> Font {
    let sprites = sprite_file_of(
        &[
            (SpriteId::new(0, 'A' as i32), A_WIDTH as u16),
            (SpriteId::new(0, 'B' as i32), B_WIDTH as u16),
        ],
        |_| 0,
    );
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

/// A `[Round]` whose draw writes `draw_text` with font 1, and nothing else.
fn round(draw_text: &str) -> FightScreenRound {
    let mut round = FightScreenRound {
        position: ANCHOR,
        ..FightScreenRound::default()
    };
    round.draw = Announcement {
        element: ElementDefinition {
            element_type: ElementType::Text {
                font: FontSelection {
                    font: 1,
                    bank: 0,
                    alignment: TextAlignment::Left,
                    tint: Tint::NONE,
                },
                text: draw_text.to_string(),
            },
            ..Default::default()
        },
        display_time: Some(DRAW_TIME),
    };
    round
}

/// One name for each member of each side, the second side's being `second_side`.
fn names(second_side: &[&str]) -> WinNames {
    let members = |names: &[&str]| names.iter().map(|name| vec![name.to_string()]).collect();
    [members(&["A"]), members(second_side)]
}

/// A draw announced, and the view showing it.
struct Drawn {
    page: Page,
    view: AnnouncementsView,
    round: FightScreenRound,
    announcements: Announcements,
    animations: AnimationFile,
    sprites: std::sync::Arc<mugen_sprites::SpriteFile>,
    fonts: MotifFonts,
}

impl Drawn {
    fn new(draw_text: &str, second_side: &[&str]) -> Self {
        let mut page = Page::new(font());
        let round = round(draw_text);
        let animations = AnimationFile::default();
        let sprites = sprite_file_of(&[], |_| 0);
        let fonts = page.fonts.clone();
        // Every `layerno` draws on the page's one layer.
        let layers = [(); FIGHT_SCREEN_LAYER_COUNT].map(|_| DrawLayer::from_layer(page.layer.id));
        let view = AnnouncementsView::create(
            &mut page.renderer,
            &mut page.images,
            layers,
            source(&sprites, &animations, &fonts),
            &round,
            names(second_side),
        )
        .unwrap();
        let mut announcements = Announcements::default();
        announcements.show(AnnouncementKind::Draw, &round, &animations);
        Self {
            page,
            view,
            round,
            announcements,
            animations,
            sprites,
            fonts,
        }
    }

    /// The widths of the letters drawn while each side's member at `fighting_members` fights.
    fn letters(&mut self, fighting_members: [usize; SIDE_COUNT]) -> Vec<f32> {
        let source = source(&self.sprites, &self.animations, &self.fonts);
        self.view
            .update(
                &mut self.page.renderer,
                &mut self.page.images,
                source,
                &self.round,
                &self.announcements,
                fighting_members,
            )
            .unwrap();
        self.page
            .quads()
            .iter()
            .map(|quad| quad.positions[3].x - quad.positions[0].x)
            .collect()
    }

    /// Survival brings in `second_side` as the second side's members.
    fn rename(&mut self, second_side: &[&str]) {
        let source = source(&self.sprites, &self.animations, &self.fonts);
        let [_, renamed] = names(second_side);
        self.view
            .rename_wins(
                &mut self.page.renderer,
                &mut self.page.images,
                source,
                &self.round,
                1,
                &renamed,
            )
            .unwrap();
    }
}

fn source<'a>(
    sprites: &'a std::sync::Arc<mugen_sprites::SpriteFile>,
    animations: &'a AnimationFile,
    fonts: &'a MotifFonts,
) -> ElementSource<'a> {
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    ElementSource {
        sprites,
        animations,
        fonts,
        space,
        perspective: None,
        flip_pixel: fight_flip_pixel(&space),
        frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: FIGHT_SCREEN_SHIFT,
    }
}

#[test]
fn a_draw_is_written_as_it_is() {
    let mut written = Drawn::new("BAB", &["AA"]);
    assert_eq!(written.letters([0, 0]), [B_WIDTH, A_WIDTH, B_WIDTH]);
    let mut placeholder = Drawn::new("A%sB", &["AA"]);
    assert_eq!(
        placeholder.letters([0, 0]),
        [A_WIDTH, B_WIDTH],
        "no name in place of %s, which the font has no letters for"
    );
}

#[test]
fn a_draw_stays_as_written_as_a_team_in_turns_changes_member() {
    let mut drawn = Drawn::new("AB", &["AA", "BBB"]);
    assert_eq!(drawn.letters([0, 0]), [A_WIDTH, B_WIDTH]);
    assert_eq!(drawn.letters([0, 1]), [A_WIDTH, B_WIDTH], "the next member");
    assert_eq!(drawn.letters([1, 1]), [A_WIDTH, B_WIDTH]);
}

#[test]
fn a_draw_stays_as_written_as_survival_brings_members_in() {
    let mut drawn = Drawn::new("AB", &["AA", "BBB"]);
    assert_eq!(drawn.letters([0, 1]), [A_WIDTH, B_WIDTH]);
    drawn.rename(&["B", "AAA"]);
    assert_eq!(drawn.letters([0, 1]), [A_WIDTH, B_WIDTH]);
    assert_eq!(drawn.letters([0, 0]), [A_WIDTH, B_WIDTH]);
}
