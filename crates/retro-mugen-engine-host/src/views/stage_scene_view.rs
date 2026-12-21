//! [`StageSceneView`]: the texts of a screen played on the stage once a match is over, the
//! continue screen's, the win screen's and survival's results'.

use engine::Renderer;
use mugen_elements::ElementDefinition;
use mugen_fonts::{TextAlignment, Tint, FULL_INTENSITY};
use mugen_geometry::Vec2;
use mugen_screens::{ContinueChoice, BUILT_IN_NO, BUILT_IN_QUESTION, BUILT_IN_YES};
use retro_mugen_game::{CombatScene, FightResources, MotifResources};

use crate::images::ScreenImages;
use crate::views::built_in_text::{built_in_fonts, built_in_text};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::fight_screen_view::{drawn_layer, layer_index, FIGHT_SCREEN_LAYER_COUNT};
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

/// Which texts show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Nothing,
    Continue(ContinueChoice),
    WinScreen,
    /// Survival's results, after this many rounds won.
    SurvivalResults(i32),
}

/// The continue screen's question, Yes and No, and the win screen's text, hidden but for the
/// scene playing.
pub(crate) struct StageSceneView {
    question: ElementView,
    yes: ElementView,
    yes_chosen: ElementView,
    no: ElementView,
    no_chosen: ElementView,
    win_text: ElementView,
    /// The layers its texts are drawn on, by `layerno`. Follows Ikemen-GO: each text is drawn on
    /// its own `layerno`, among the fight's layers; the screen's own texts on the last.
    layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    /// Survival's results' text once it says how many rounds were won: it is made as they start.
    results_text: Option<ElementView>,
    shown: Shown,
}

impl StageSceneView {
    /// Makes the texts, hidden, each on the one of `layers`, by `layerno`, that it names.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        mut layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
        resources: &MotifResources,
        fight: &FightResources,
    ) -> anyhow::Result<Self> {
        let motif = &resources.motif;
        let definition = &motif.continue_screen;
        let anchor = definition.position;
        // Our own rule: the continue screen's own keys are drawn as any fight screen element is,
        // with the fight screen's fonts, sprites and animations, as it plays over the fight. A
        // flip moves them as it moves a motif screen's elements, not at all: Ikemen-GO draws the
        // continue screen as a screen of the motif.
        let fight_source = ElementSource {
            sprites: &fight.fight_sprites,
            animations: &fight.fight_screen.animations,
            fonts: &fight.fonts,
            space: resources.space,
            perspective: None,
            flip_pixel: MOTIF_FLIP_PIXEL,
            frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: screen_pixel_shift(&resources.space),
        };
        let built_in_fonts = built_in_fonts(resources.space.local.width);
        let built_in_source = ElementSource {
            fonts: &built_in_fonts,
            ..fight_source
        };
        // Follows Ikemen-GO: the screen's own texts are drawn on the last layer, centred.
        // The screen writes each of its elements the motif doesn't draw itself, one by one, as
        // Ikemen-GO fills each from its own defaults.
        let mut make = |element: &ElementDefinition, built_in: Option<(&str, Vec2, Tint)>| match built_in {
            Some((text, offset, tint)) => {
                // Follows Ikemen-GO: the screen's own texts are drawn on the last layer, centred.
                let element = ElementDefinition {
                    offset,
                    ..built_in_text(text, TextAlignment::Center, tint)
                };
                let last = &mut layers[FIGHT_SCREEN_LAYER_COUNT - 1];
                ElementView::create_on_layer(renderer, images, last, built_in_source, &element, anchor)
            }
            None => match drawn_layer(element) {
                Some(layer) => ElementView::create_on_layer(
                    renderer,
                    images,
                    &mut layers[layer_index(layer)],
                    fight_source,
                    element,
                    anchor,
                ),
                None => Ok(ElementView::empty()),
            },
        };
        let [writes_question, writes_yes, writes_yes_chosen, writes_no, writes_no_chosen] = definition.writes_its_own();
        let question = make(
            &definition.question,
            writes_question.then_some((BUILT_IN_QUESTION, Vec2::ZERO, Tint::NONE)),
        )?;
        let yes = make(
            &definition.yes,
            writes_yes.then_some((BUILT_IN_YES, BUILT_IN_YES_OFFSET, NOT_CHOSEN)),
        )?;
        let yes_chosen = make(
            &definition.yes_active,
            writes_yes_chosen.then_some((BUILT_IN_YES, BUILT_IN_YES_OFFSET, Tint::NONE)),
        )?;
        let no = make(
            &definition.no,
            writes_no.then_some((BUILT_IN_NO, BUILT_IN_NO_OFFSET, NOT_CHOSEN)),
        )?;
        let no_chosen = make(
            &definition.no_active,
            writes_no_chosen.then_some((BUILT_IN_NO, BUILT_IN_NO_OFFSET, Tint::NONE)),
        )?;
        let win_text = match drawn_layer(&motif.win_screen.text) {
            Some(layer) => ElementView::create_on_layer(
                renderer,
                images,
                &mut layers[layer_index(layer)],
                motif_source(resources),
                &motif.win_screen.text,
                Vec2::ZERO,
            )?,
            None => ElementView::empty(),
        };
        Ok(Self {
            question,
            yes,
            yes_chosen,
            no,
            no_chosen,
            win_text,
            layers,
            results_text: None,
            shown: Shown::Nothing,
        })
    }

    /// Shows the elements of `scene` at the frames their animations are at, and hides the
    /// others.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        fight: &FightResources,
        scene: Option<&CombatScene>,
    ) -> anyhow::Result<()> {
        let shown = match scene {
            None => Shown::Nothing,
            Some(CombatScene::Continue { state, .. }) => Shown::Continue(state.choice),
            Some(CombatScene::WinScreen { .. }) => Shown::WinScreen,
            Some(CombatScene::SurvivalResults { rounds_won, .. }) => Shown::SurvivalResults(*rounds_won),
        };
        if shown != self.shown {
            self.show(renderer, images, resources, shown)?;
        }
        let motif = &resources.motif;
        match scene {
            None => {}
            Some(CombatScene::Continue { elements, .. }) => {
                let definition = &motif.continue_screen;
                let frames = elements.frames(definition.elements(), &fight.fight_screen.animations);
                let views = [
                    &mut self.question,
                    &mut self.yes,
                    &mut self.yes_chosen,
                    &mut self.no,
                    &mut self.no_chosen,
                ];
                for (view, frame) in views.into_iter().zip(frames) {
                    view.show_frame(renderer, images, &fight.fight_sprites, frame)?;
                }
            }
            Some(CombatScene::WinScreen { elements, .. }) => {
                let [frame] = elements.frames([&motif.win_screen.text], &motif.animations);
                self.win_text
                    .show_frame(renderer, images, &resources.motif_sprites, frame)?;
            }
            Some(CombatScene::SurvivalResults { elements, .. }) => {
                let [frame] = elements.frames([&motif.survival_results.text], &motif.animations);
                let layer = drawn_layer(&motif.survival_results.text).map(layer_index);
                if let (Some(text), Some(layer)) = (&mut self.results_text, layer) {
                    // Made when the results show, so nothing else writes it if it waited for a face.
                    text.write_waiting_text(renderer, images, &mut self.layers[layer], &resources.fonts)?;
                    text.show_frame(renderer, images, &resources.motif_sprites, frame)?;
                }
            }
        }
        Ok(())
    }

    /// Shows the elements of `shown`, and hides the others.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        shown: Shown,
    ) -> anyhow::Result<()> {
        self.shown = shown;
        if let Some(text) = self.results_text.take() {
            text.remove(renderer)?;
        }
        if let Shown::SurvivalResults(rounds_won) = shown {
            let definition = &resources.motif.survival_results;
            if let Some(layer) = drawn_layer(&definition.text) {
                let text = definition.text_after(rounds_won);
                let mut view = ElementView::create_on_layer(
                    renderer,
                    images,
                    &mut self.layers[layer_index(layer)],
                    motif_source(resources),
                    &text,
                    Vec2::ZERO,
                )?;
                view.set_visible(renderer, true)?;
                self.results_text = Some(view);
            }
        }
        let continuing = matches!(shown, Shown::Continue(_));
        let yes = shown == Shown::Continue(ContinueChoice::Yes);
        let no = shown == Shown::Continue(ContinueChoice::No);
        self.question.set_visible(renderer, continuing)?;
        self.yes.set_visible(renderer, no)?;
        self.yes_chosen.set_visible(renderer, yes)?;
        self.no.set_visible(renderer, yes)?;
        self.no_chosen.set_visible(renderer, no)?;
        self.win_text.set_visible(renderer, shown == Shown::WinScreen)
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
