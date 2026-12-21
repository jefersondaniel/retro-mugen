//! [`Animation`]: one action, its elements and where it loops.

use mugen_sprites::SpriteId;
use mugen_text::TextSection;

use crate::action_reader::ActionReader;
use crate::{ActionProblem, AnimationElement};

/// How a total time, and an element's written time, say an element lasts forever.
pub(crate) const NEVER_ENDS: i32 = -1;

/// One action: elements shown in order, then repeated from the loop start.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Animation {
    pub number: i32,
    elements: Vec<AnimationElement>,
    loop_start: usize,
    /// What [`total_time_or_never`](Self::total_time_or_never) gives.
    total_time: i32,
    /// What [`loop_start_time`](Self::loop_start_time) gives.
    loop_return_time: i32,
    /// What [`pre_loop_time`](Self::pre_loop_time) gives.
    pre_loop_time: i32,
}

impl Animation {
    /// Reads a `[Begin Action N]` section, adding the problems of its box lists to
    /// `problems`. Absent when it has no elements.
    pub fn from_section(number: i32, section: &TextSection, problems: &mut Vec<ActionProblem>) -> Option<Self> {
        ActionReader::read(number, section, problems)
    }

    /// An animation of a single sprite shown forever.
    pub fn single_sprite(sprite: SpriteId) -> Self {
        Self::new(-1, vec![AnimationElement::still(sprite)], None, NEVER_ENDS)
    }

    /// An action of at least one element, whose written times sum
    /// ([`summed_with`](Self::summed_with)) to `total_time`. Without a loop start it loops from
    /// the first, and so it does from a loop start past its last element. The reader never
    /// gives one: a `Loopstart` with no element after it gives way to the loop start in effect
    /// when the last element was read.
    pub(crate) fn new(
        number: i32,
        elements: Vec<AnimationElement>,
        loop_start: Option<usize>,
        total_time: i32,
    ) -> Self {
        debug_assert!(!elements.is_empty());
        let loop_start = match loop_start {
            None => 0,
            Some(index) if index < elements.len() => index,
            Some(_) => 0,
        };
        let before_loop = &elements[..loop_start];
        let loop_return_time = before_loop
            .iter()
            .fold(0, |summed: i32, element| summed.saturating_add(element.written_time));
        // Summed as the total time is, from the last -1 on, but only up to the loop start.
        let pre_loop_time = if total_time == NEVER_ENDS {
            0
        } else {
            let last_never_ending = elements
                .iter()
                .rposition(|element| element.written_time == NEVER_ENDS)
                .unwrap_or(0);
            before_loop
                .iter()
                .skip(last_never_ending)
                .fold(0, |summed: i32, element| summed.saturating_add(element.written_time))
        };
        Self {
            number,
            elements,
            loop_start,
            total_time,
            loop_return_time,
            pre_loop_time,
        }
    }

    /// `summed` with an element's `written` time added: a -1 starts the sum
    /// again from -1, and any other time, one below -1 too, is added to it.
    pub(crate) fn summed_with(summed: i32, written: i32) -> i32 {
        if written == NEVER_ENDS {
            NEVER_ENDS
        } else {
            summed.saturating_add(written)
        }
    }

    pub fn elements(&self) -> &[AnimationElement] {
        &self.elements
    }

    pub fn loop_start(&self) -> usize {
        self.loop_start
    }

    /// [`total_time_or_never`](Self::total_time_or_never) when it is a length, of 0 or more.
    /// `None` for an action that never ends, and for the rare one whose times sum below 0.
    pub fn total_time(&self) -> Option<u32> {
        u32::try_from(self.total_time).ok()
    }

    /// The action's length, for playing it, for what reads its time and for
    /// what plays it once and then goes (explods with `removetime = -2`, sparks): its elements'
    /// written times added in order, where a -1 starts the sum again from -1 and any other time,
    /// one below -1 too, is added. -1 says it never ends, as for an action that ends on a -1; an
    /// action timed 4, -1, 3 has 2, so it plays its first element and loops after 2 ticks. Follows
    /// Ikemen-GO, which adds the times this way as it reads an action.
    pub fn total_time_or_never(&self) -> i32 {
        self.total_time
    }

    /// Whether it plays on for ever, never looping.
    pub fn never_ends(&self) -> bool {
        self.total_time == NEVER_ENDS
    }

    /// Every sprite the animation shows, for loading them ahead of time.
    pub fn sprites(&self) -> impl Iterator<Item = SpriteId> + '_ {
        self.elements.iter().map(|element| element.sprite)
    }

    /// The tick, from its start, that the loop goes back to: the written times of the elements
    /// before the loop start added, one below 0 included as written, so it is below 0 when
    /// those sum below 0. Follows Ikemen-GO.
    pub fn loop_start_time(&self) -> i32 {
        self.loop_return_time
    }

    /// The written times of the elements before the loop start added, from the last -1 of the
    /// action on, and 0 for an action that never ends. When it is below 0, the loop shows the
    /// first element on the ticks where the time reaches the total time plus it, or the loop
    /// start's time. Follows Ikemen-GO.
    pub(crate) fn pre_loop_time(&self) -> i32 {
        self.pre_loop_time
    }
}
