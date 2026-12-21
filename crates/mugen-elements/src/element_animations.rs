//! [`ElementAnimations`]: the animations of some elements of a screen, playing.

use mugen_animations::{AnimationFile, AnimationFrame};

use crate::{ElementDefinition, ElementState};

/// Where the animations of `COUNT` elements of a screen are: the elements are given in the same
/// order every time. Each element's picture follows its [`ElementState`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ElementAnimations<const COUNT: usize> {
    states: [ElementState; COUNT],
}

impl<const COUNT: usize> Default for ElementAnimations<COUNT> {
    fn default() -> Self {
        Self {
            states: [ElementState::new(); COUNT],
        }
    }
}

impl<const COUNT: usize> ElementAnimations<COUNT> {
    /// One tick of every element's picture, given which show this tick.
    pub fn step(&mut self, elements: [&ElementDefinition; COUNT], shown: [bool; COUNT], animations: &AnimationFile) {
        for ((element, state), shown) in elements.into_iter().zip(&mut self.states).zip(shown) {
            element.step(animations, state, shown);
        }
    }

    /// The frame each element shows, `None` for one that isn't an animation. One not started
    /// yet shows its first.
    pub fn frames(
        &self,
        elements: [&ElementDefinition; COUNT],
        animations: &AnimationFile,
    ) -> [Option<AnimationFrame>; COUNT] {
        let mut frames = [None; COUNT];
        for ((element, state), frame) in elements.into_iter().zip(&self.states).zip(&mut frames) {
            *frame = element.animation_frame(animations, state);
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_sprites::SpriteId;
    use mugen_text::TextFile;

    use super::*;

    const ACTIONS: &str = "[Begin Action 900]\n1,0, 0,0, 2\n1,1, 0,0, 2\n";

    fn elements() -> (ElementDefinition, ElementDefinition, AnimationFile) {
        let text = TextFile::parse(&format!("[Screen]\nmoving.anim = 900\nstill.spr = 1,0\n{ACTIONS}"));
        let section = text.section("Screen").unwrap();
        (
            ElementDefinition::from_section(section, "moving"),
            ElementDefinition::from_section(section, "still"),
            AnimationFile::from_text(&text),
        )
    }

    const FIRST: SpriteId = SpriteId::new(1, 0);
    const SECOND: SpriteId = SpriteId::new(1, 1);

    #[test]
    fn each_element_plays_its_own_action_and_others_show_no_frame() {
        let (moving, still, animations) = elements();
        let mut playing = ElementAnimations::<2>::default();
        let mut sprites = Vec::new();
        for _ in 0..4 {
            playing.step([&moving, &still], [true, true], &animations);
            let [moving_frame, still_frame] = playing.frames([&moving, &still], &animations);
            assert_eq!(still_frame, None);
            sprites.push(moving_frame.unwrap().sprite);
        }
        assert_eq!(sprites, [FIRST, FIRST, SECOND, SECOND]);
    }

    #[test]
    fn an_element_starts_when_it_first_shows_and_goes_on_hidden() {
        let (moving, still, animations) = elements();
        let mut playing = ElementAnimations::<2>::default();
        let mut sprites = Vec::new();
        // Hidden for two ticks, shown for one, hidden for three, then shown: it starts on the
        // tick it first shows, moves on while hidden, and loops back to its first frame, the
        // action's loop start, after its four ticks.
        for shown in [false, false, true, false, false, false, true, true] {
            playing.step([&moving, &still], [shown, shown], &animations);
            let [moving_frame, _] = playing.frames([&moving, &still], &animations);
            sprites.push(moving_frame.unwrap().sprite);
        }
        assert_eq!(sprites, [FIRST, FIRST, FIRST, FIRST, SECOND, SECOND, FIRST, FIRST]);
    }
}
