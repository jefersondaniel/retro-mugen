//! [`StageSceneView`]: the texts of a screen played on the stage once a match is over, the
//! continue screen's, the win screen's and survival's results'.
//!
//! They are made as their screen starts, a share a frame while the game waits. The match has just
//! faded to black and the screen fades in from it, so the wait is a few frames more of black, and
//! through the fight nothing of them is held: a motif may draw a whole screen as one letter.

use engine::Renderer;
use mugen_elements::ElementDefinition;
use mugen_fonts::{TextAlignment, Tint, FULL_INTENSITY};
use mugen_geometry::Vec2;
use mugen_screens::{BUILT_IN_NO, BUILT_IN_QUESTION, BUILT_IN_YES};
use retro_mugen_game::{CombatScene, FightResources, MotifResources};

use crate::images::ScreenImages;
use crate::views::built_in_text::{built_in_fonts, built_in_text};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::fight_making::{DrawnFrom, ElementMaking, Shown};
use crate::views::fight_screen_view::{drawn_layer, layer_index, FIGHT_SCREEN_LAYER_COUNT};
use crate::views::picture_plan::PreparationBudget;
use crate::views::text::screen_pixel_shift;

/// Where the screen's own Yes and No are drawn from, against `pos`, centred. Follows Ikemen-GO's
/// defaults for `yes.offset` and `no.offset`: Yes a little to the left and No a little to the right,
/// both a line under the question.
const BUILT_IN_YES_OFFSET: Vec2 = Vec2::new(-17.0, 20.0);
const BUILT_IN_NO_OFFSET: Vec2 = Vec2::new(15.0, 20.0);
/// How bright the screen's own answer not chosen is, out of 255; the one chosen is white.
/// Follows Ikemen-GO.
const NOT_CHOSEN_LEVEL: u32 = 191;
/// The most a colour level out of 255 is.
const FULL_LEVEL: u32 = 255;
/// The tint of the screen's own answer not chosen.
const NOT_CHOSEN: Tint = {
    let level = (NOT_CHOSEN_LEVEL * FULL_INTENSITY as u32 / FULL_LEVEL) as u16;
    Tint {
        red: level,
        green: level,
        blue: level,
    }
};

/// Which screen plays on the stage.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SceneKind {
    Continue,
    WinScreen,
    /// Survival's results, after this many rounds won.
    SurvivalResults(i32),
}

impl SceneKind {
    fn of(scene: &CombatScene) -> Self {
        match scene {
            CombatScene::Continue { .. } => Self::Continue,
            CombatScene::WinScreen { .. } => Self::WinScreen,
            CombatScene::SurvivalResults { rounds_won, .. } => Self::SurvivalResults(*rounds_won),
        }
    }

    /// The one text of the win screen or of survival's results.
    fn motif_text(self, resources: &MotifResources) -> Option<ElementDefinition> {
        let motif = &resources.motif;
        match self {
            Self::Continue => None,
            Self::WinScreen => Some(motif.win_screen.text.clone()),
            Self::SurvivalResults(rounds_won) => Some(motif.survival_results.text_after(rounds_won)),
        }
    }

    /// What its texts show, none of which changes while it plays. The texts the program writes
    /// itself are left out: they have a font of its own.
    fn shown(self, resources: &MotifResources, fight: &FightResources) -> anyhow::Result<Shown> {
        let mut shown = Shown::default();
        if let Some(text) = self.motif_text(resources) {
            shown.list_unchanging(&text, drawn_from(motif_source(resources)))?;
            return Ok(shown);
        }
        let screen = &resources.motif.continue_screen;
        for (element, writes_its_own) in screen.elements().into_iter().zip(screen.writes_its_own()) {
            if !writes_its_own {
                shown.list_unchanging(element, drawn_from(continue_source(resources, fight)))?;
            }
        }
        Ok(shown)
    }
}

/// The texts of the screen playing, shown while it does.
enum SceneTexts {
    /// The question, Yes, Yes chosen, No and No chosen.
    Continue(Box<[ElementView; 5]>),
    /// The win screen's text, or survival's results' once it says how many rounds were won.
    Motif(Box<ElementView>),
}

/// How far the texts of the screen playing are.
enum Progress {
    /// What they show is being made.
    Making(ElementMaking),
    Made(SceneTexts),
}

/// The texts of the screen playing on the stage once the match is over: none before.
pub(crate) struct StageSceneView {
    /// The layers its texts are drawn on, by `layerno`. Follows Ikemen-GO: each text is drawn on
    /// its own `layerno`, among the fight's layers; the screen's own texts on the last.
    layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    /// Those of the one screen that ends a match, which goes with the fight.
    progress: Option<Progress>,
}

impl StageSceneView {
    /// A view that draws on `layers`, by `layerno`, with nothing made yet.
    pub(crate) fn new(layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT]) -> Self {
        Self { layers, progress: None }
    }

    /// Whether the texts of the screen playing are made.
    pub(crate) fn is_made(&self) -> bool {
        matches!(self.progress, Some(Progress::Made(_)))
    }

    /// Makes the next of what `scene` shows that `budget` allows, and its texts once all of that is
    /// made. True while some was left to make: `scene` can't show yet.
    pub(crate) fn advance(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        fight: &FightResources,
        scene: &CombatScene,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        let kind = SceneKind::of(scene);
        let progress = match &mut self.progress {
            Some(progress) => progress,
            none => none.insert(Progress::Making(ElementMaking::new(
                images,
                kind.shown(resources, fight)?,
            ))),
        };
        let Progress::Making(making) = progress else {
            return Ok(false);
        };
        if !making.advance(renderer, images, budget)? {
            return Ok(true);
        }
        let layers = &mut self.layers;
        let texts = match kind.motif_text(resources) {
            Some(text) => SceneTexts::Motif(Box::new(motif_text_view(renderer, images, layers, resources, &text)?)),
            None => SceneTexts::Continue(Box::new(continue_views(renderer, images, layers, resources, fight)?)),
        };
        self.progress = Some(Progress::Made(texts));
        Ok(false)
    }

    /// Shows the texts of `scene`, once [`advance`](Self::advance) has made them, at the frames
    /// their animations are at.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        fight: &FightResources,
        scene: Option<&CombatScene>,
    ) -> anyhow::Result<()> {
        let (Some(scene), Some(Progress::Made(texts))) = (scene, &mut self.progress) else {
            return Ok(());
        };
        let motif = &resources.motif;
        let (definition, elements, view) = match (scene, texts) {
            (CombatScene::Continue { state, elements, .. }, SceneTexts::Continue(views)) => {
                let definitions = motif.continue_screen.elements();
                let frames = elements.frames(definitions, &fight.fight_screen.animations);
                let shown = state.choice.shown_elements();
                for (index, view) in views.iter_mut().enumerate() {
                    if let Some(layer) = drawn_layer(definitions[index]).map(layer_index) {
                        view.write_waiting_text(renderer, images, &mut self.layers[layer], &fight.fonts)?;
                    }
                    view.set_visible(renderer, shown[index])?;
                    view.show_frame(renderer, images, &fight.fight_sprites, frames[index])?;
                }
                return Ok(());
            }
            (CombatScene::WinScreen { elements, .. }, SceneTexts::Motif(view)) => {
                (&motif.win_screen.text, elements, view)
            }
            (CombatScene::SurvivalResults { elements, .. }, SceneTexts::Motif(view)) => {
                (&motif.survival_results.text, elements, view)
            }
            _ => return Ok(()),
        };
        let [frame] = elements.frames([definition], &motif.animations);
        if let Some(layer) = drawn_layer(definition).map(layer_index) {
            view.write_waiting_text(renderer, images, &mut self.layers[layer], &resources.fonts)?;
        }
        view.set_visible(renderer, true)?;
        view.show_frame(renderer, images, &resources.motif_sprites, frame)
    }
}

/// The view, hidden, of `text`, one of the motif's own, on the one of `layers` it names.
fn motif_text_view(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layers: &mut [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    resources: &MotifResources,
    text: &ElementDefinition,
) -> anyhow::Result<ElementView> {
    let Some(layer) = drawn_layer(text).map(layer_index) else {
        return Ok(ElementView::empty());
    };
    ElementView::create_on_layer(
        renderer,
        images,
        &mut layers[layer],
        motif_source(resources),
        text,
        Vec2::ZERO,
    )
}

/// The views, hidden, of the continue screen's elements in their order, each on the one of `layers`
/// it names.
fn continue_views(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layers: &mut [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    resources: &MotifResources,
    fight: &FightResources,
) -> anyhow::Result<[ElementView; 5]> {
    let definition = &resources.motif.continue_screen;
    let anchor = definition.position;
    let source = continue_source(resources, fight);
    let built_in_fonts = built_in_fonts(resources.space.local.width);
    let built_in_source = ElementSource {
        fonts: &built_in_fonts,
        ..source
    };
    // What the screen writes itself for each of its elements the motif doesn't draw, one by one,
    // as Ikemen-GO fills each from its own defaults.
    let built_in = [
        (BUILT_IN_QUESTION, Vec2::ZERO, Tint::NONE),
        (BUILT_IN_YES, BUILT_IN_YES_OFFSET, NOT_CHOSEN),
        (BUILT_IN_YES, BUILT_IN_YES_OFFSET, Tint::NONE),
        (BUILT_IN_NO, BUILT_IN_NO_OFFSET, NOT_CHOSEN),
        (BUILT_IN_NO, BUILT_IN_NO_OFFSET, Tint::NONE),
    ];
    let mut views = [(); 5].map(|()| ElementView::empty());
    let elements = definition.elements().into_iter().zip(definition.writes_its_own());
    for ((view, (element, writes_its_own)), (text, offset, tint)) in views.iter_mut().zip(elements).zip(built_in) {
        if writes_its_own {
            // Follows Ikemen-GO: the screen's own texts are drawn on the last layer, centred.
            let element = ElementDefinition {
                offset,
                ..built_in_text(text, TextAlignment::Center, tint)
            };
            let last = &mut layers[FIGHT_SCREEN_LAYER_COUNT - 1];
            *view = ElementView::create_on_layer(renderer, images, last, built_in_source, &element, anchor)?;
        } else if let Some(layer) = drawn_layer(element).map(layer_index) {
            *view = ElementView::create_on_layer(renderer, images, &mut layers[layer], source, element, anchor)?;
        }
    }
    Ok(views)
}

/// What the continue screen's own elements are drawn from. Our own rule: as any fight screen
/// element is, with the fight screen's fonts, sprites and animations, as it plays over the fight. A
/// flip moves them as it moves a motif screen's elements, not at all: Ikemen-GO draws the continue
/// screen as a screen of the motif.
fn continue_source<'a>(resources: &MotifResources, fight: &'a FightResources) -> ElementSource<'a> {
    ElementSource {
        sprites: &fight.fight_sprites,
        animations: &fight.fight_screen.animations,
        fonts: &fight.fonts,
        space: resources.space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&resources.space),
    }
}

/// The files `source` draws from.
fn drawn_from(source: ElementSource<'_>) -> DrawnFrom<'_> {
    DrawnFrom {
        sprites: source.sprites,
        animations: source.animations,
        fonts: source.fonts,
    }
}

/// What the motif's own elements are drawn from: its sprites, animations and fonts.
fn motif_source(resources: &MotifResources) -> ElementSource<'_> {
    ElementSource {
        sprites: &resources.motif_sprites,
        animations: &resources.motif.animations,
        fonts: &resources.fonts,
        space: resources.space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&resources.space),
    }
}
