//! [`FightMaking`]: the images a fight's stage and fight screen show, made a share a frame while
//! the screen before the fight shows, so that no frame makes them all. What a screen played on the
//! stage after the match shows isn't among them: it is made as that screen starts
//! (`stage_scene_view.rs`), with the same [`ElementMaking`].

use std::collections::VecDeque;
use std::sync::Arc;

use engine::Renderer;
use mugen_animations::{AnimationFile, Flip};
use mugen_elements::{ElementDefinition, ElementPicture, ElementType};
use mugen_fonts::{Font, GlyphCodes};
use mugen_sprites::SpriteFile;
use retro_mugen_game::{FightResources, FightSprites, MemoryBudget};

use crate::images::{ScreenImages, SharedFonts};
use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::fight_screen_view::drawn_layer;
use crate::views::picture_plan::{PicturePlan, PlanProgress, PreparationBudget};
use crate::views::text::{font_named, MotifFonts};
use crate::views::turned_letters::LetterTurn;

/// A font a text of the fight screen is written with: which way it faces and its colour bank.
struct WantedFont {
    font: Arc<Font>,
    flip: Flip,
    bank: i32,
    /// The letters it is made for.
    letters: GlyphCodes,
}

/// The pictures and fonts of some elements being made.
pub(crate) struct ElementMaking {
    plan: PicturePlan,
    progress: PlanProgress,
    fonts: VecDeque<WantedFont>,
}

impl ElementMaking {
    /// What `shown` lists being made into `images`, with nothing made yet.
    pub(crate) fn new(images: &mut ScreenImages, shown: Shown) -> Self {
        let Shown { plan, fonts } = shown;
        let progress = PlanProgress::new(images, &plan);
        Self { plan, progress, fonts }
    }

    /// Makes the next of the pictures that `budget` allows, then the fonts, a few letters or a font
    /// a call, and has the GPU take what is made. True when nothing was left to make.
    pub(crate) fn advance(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        if !self.progress.is_finished(&self.plan) {
            self.progress.make(renderer, images, &self.plan, budget)?;
        } else if let Some(wanted) = self.fonts.front() {
            let fonts = images.fonts();
            if !fonts.read_ahead(&wanted.font, wanted.bank, wanted.letters, budget.pixels()) {
                fonts.make(renderer, &wanted.font, wanted.flip, wanted.bank, wanted.letters)?;
                self.fonts.pop_front();
            }
        } else {
            return Ok(true);
        }
        images.send(renderer);
        Ok(false)
    }
}

/// A fight's images being made. Its view, made with them once they are, makes nothing large.
pub(crate) struct FightMaking {
    images: ScreenImages,
    making: ElementMaking,
    sprites: FightSprites,
}

impl FightMaking {
    /// Lists what `fight` shows, with nothing made yet. `sprites` are its characters', which its
    /// view makes.
    pub(crate) fn new(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        fight: &FightResources,
        sprites: FightSprites,
        budget: MemoryBudget,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?.with_allowance(budget.showing_screen());
        let mut shown = Shown::default();
        shown
            .plan
            .list_background(&fight.stage.background, &fight.stage_sprites, &fight.stage.animations)?;
        let of_the_fight_screen = DrawnFrom {
            sprites: &fight.fight_sprites,
            animations: &fight.fight_screen.animations,
            fonts: &fight.fonts,
        };
        for element in fight.fight_screen.elements_in(&fight.teams) {
            shown.list(element, of_the_fight_screen)?;
        }
        let making = ElementMaking::new(&mut images, shown);
        Ok(Self {
            images,
            making,
            sprites,
        })
    }

    /// Makes the next of it that `budget` allows, as [`ElementMaking::advance`] does. True when
    /// nothing was left to make.
    pub(crate) fn advance(&mut self, renderer: &mut Renderer, budget: PreparationBudget) -> anyhow::Result<bool> {
        self.making.advance(renderer, &mut self.images, budget)
    }

    /// The images made, and the characters' sprites, for the fight's view.
    pub(crate) fn into_parts(self) -> (ScreenImages, FightSprites) {
        (self.images, self.sprites)
    }

    /// What the engine holds for it.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.destroy(renderer)
    }
}

/// What elements show, being listed.
#[derive(Default)]
pub(crate) struct Shown {
    plan: PicturePlan,
    fonts: VecDeque<WantedFont>,
}

/// The files an element is drawn from.
#[derive(Clone, Copy)]
pub(crate) struct DrawnFrom<'a> {
    pub(crate) sprites: &'a Arc<SpriteFile>,
    pub(crate) animations: &'a AnimationFile,
    pub(crate) fonts: &'a MotifFonts,
}

impl Shown {
    /// Lists the pictures `element` shows, or the whole font it is written with, for an element of a
    /// screen some texts of which change.
    fn list(&mut self, element: &ElementDefinition, from: DrawnFrom) -> anyhow::Result<()> {
        self.list_written(element, from, |_| GlyphCodes::ALL)
    }

    /// Lists the pictures `element` shows, or the letters of its font it writes, for an element of a
    /// screen none of whose texts change.
    pub(crate) fn list_unchanging(&mut self, element: &ElementDefinition, from: DrawnFrom) -> anyhow::Result<()> {
        self.list_written(element, from, GlyphCodes::of_text)
    }

    /// Lists what `element` shows: of its font, the letters `letters` gives for its text.
    fn list_written(
        &mut self,
        element: &ElementDefinition,
        from: DrawnFrom,
        letters: impl FnOnce(&str) -> GlyphCodes,
    ) -> anyhow::Result<()> {
        if !element.draws_something() || drawn_layer(element).is_none() {
            return Ok(());
        }
        match element.picture_in(from.animations) {
            ElementPicture::Still(sprite) => self.plan.list(from.sprites, sprite, ANIMATION_MASK),
            ElementPicture::Action(animation) => self.plan.list_animation(animation, from.sprites)?,
            ElementPicture::Text => {
                if let Some(wanted) = wanted_font(element, from.fonts, letters) {
                    self.want(wanted);
                }
            }
            ElementPicture::Nothing => {}
        }
        Ok(())
    }

    /// Adds `wanted`, its letters with those wanted of the same font already: texts of one font share
    /// it.
    fn want(&mut self, wanted: WantedFont) {
        let same = |known: &&mut WantedFont| {
            Arc::ptr_eq(&known.font, &wanted.font) && known.flip == wanted.flip && known.bank == wanted.bank
        };
        match self.fonts.iter_mut().find(same) {
            Some(known) => known.letters = known.letters.and(wanted.letters),
            None => self.fonts.push_back(wanted),
        }
    }
}

/// The font `element` is written with, and the letters of it `letters` gives for its text. None for
/// a turned text, whose letters are sprites, and for one that isn't among `fonts`.
fn wanted_font(
    element: &ElementDefinition,
    fonts: &MotifFonts,
    letters: impl FnOnce(&str) -> GlyphCodes,
) -> Option<WantedFont> {
    let ElementType::Text { font: selection, text } = &element.element_type else {
        return None;
    };
    if LetterTurn::of(element, None).is_some() {
        return None;
    }
    let font = font_named(fonts, *selection)?;
    Some(WantedFont {
        font: Arc::clone(font),
        flip: element.flip,
        bank: selection.bank,
        letters: letters(text),
    })
}
