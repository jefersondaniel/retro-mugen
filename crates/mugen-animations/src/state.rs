//! [`AnimationState`]: where an animation is, and how it moves on each tick.

use mugen_geometry::Vec2;
use mugen_sprites::{Blending, SpriteId};

use crate::animation::NEVER_ENDS;
use crate::{Animation, AnimationElement, ElementDuration, Flip};

/// Where an animation is: the only part of it that changes over time.
///
/// Each tick, [`AnimationState::step`] picks the element to show and then
/// advances the time. Drawing uses the element picked by the last step.
///
/// It plays an action as Ikemen-GO does: it holds the element it is in and how long it has
/// been in it, and passes over elements whose written time isn't above 0, but for a -1 that
/// ends the action. The time, read by `AnimTime` and `AnimElemTime`, goes on beside them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AnimationState {
    /// Ticks since the animation started. When it reaches the action's length it goes back
    /// to [`Animation::loop_start_time`] in the same step that adds the tick, so after a loop
    /// it never reads the loop start's time again. It can go below 0, where the elements before
    /// the loop start sum below 0.
    time: i32,
    /// The element the time is in: the next step shows it, unless that step finds the action
    /// over or passes over it.
    current: usize,
    /// The ticks `current` has been shown.
    current_time: i32,
    /// The element shown, picked by the last step.
    element: usize,
    /// The ticks `element` had been shown when it was picked, for moving into the next.
    shown_time: i32,
    looped: bool,
}

impl AnimationState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hands `fold` everything it holds, each as a 64-bit word in a fixed order, for a hash of
    /// the state it is part of.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self {
            time,
            current,
            current_time,
            element,
            shown_time,
            looped,
        } = self;
        fold(u64::from(time.cast_unsigned()));
        fold(*current as u64);
        fold(u64::from(current_time.cast_unsigned()));
        fold(*element as u64);
        fold(u64::from(shown_time.cast_unsigned()));
        fold(u64::from(*looped));
    }

    /// An animation about to show its element `number`, from 1. An element it doesn't have,
    /// 0 and below included, starts it from its first. Its time is where that element starts
    /// ([`AnimationElement`]'s start offset), so `AnimElemTime` of it reads 0. Follows
    /// Ikemen-GO, which first passes over elements whose time isn't above 0, as a step does.
    pub fn at_element(animation: &Animation, number: i32) -> Self {
        let elements = animation.elements();
        let index = usize::try_from(number.saturating_sub(1))
            .ok()
            .filter(|&index| index < elements.len())
            .unwrap_or(0);
        let mut state = Self {
            current: index,
            element: index,
            ..Self::default()
        };
        state.pick_shown(animation);
        state.time = elements[state.current].start_time.saturating_add(state.current_time);
        state
    }

    /// Shows the element of its time, then moves the time on. Follows Ikemen-GO.
    pub fn step(&mut self, animation: &Animation) {
        self.show(animation);
        self.advance(animation);
    }

    /// The first half of a [`step`](Self::step): picks the element of its time to show, without
    /// moving the time on. Showing again before the time moves on picks the same. A fight picks
    /// a player's element before it looks for hits, as the boxes of a tick are those of the
    /// element it shows. Follows Ikemen-GO.
    pub fn show(&mut self, animation: &Animation) {
        let elements = animation.elements();
        if self.current >= elements.len() {
            // A state kept from a longer action goes on from the first element.
            self.current = 0;
            self.current_time = 0;
        }
        self.looped = false;
        self.pick_shown(animation);
    }

    /// The second half of a [`step`](Self::step): moves the time on from the element
    /// [`show`](Self::show) picked.
    pub fn advance(&mut self, animation: &Animation) {
        let elements = animation.elements();
        if elements[self.current].written_time <= 0 {
            self.move_on(animation);
        }
        if let Some(current) = elements.get(self.current) {
            self.current_time = self.current_time.saturating_add(1);
            if self.current_time >= current.written_time {
                self.move_on(animation);
                if self.current >= elements.len() {
                    self.current = animation.loop_start();
                }
            }
        } else {
            self.current = animation.loop_start();
        }
        let total_time = animation.total_time_or_never();
        if !animation.never_ends() && self.time >= total_time {
            self.time = animation.loop_start_time();
            self.looped = true;
        }
        self.time = self.time.saturating_add(1);
    }

    /// Picks the element to show: at the action's end the loop start, passing over elements
    /// whose time isn't above 0, and on the ticks of a loop that goes back to a time below 0
    /// where Ikemen-GO shows it, the first element.
    fn pick_shown(&mut self, animation: &Animation) {
        let total_time = animation.total_time_or_never();
        if total_time > 0 {
            if self.time >= total_time {
                self.current_time = 0;
                self.current = animation.loop_start();
            }
            self.current = first_shown_from(animation.elements(), self.current);
            let time = i64::from(self.time);
            let loop_return_time = i64::from(animation.loop_start_time());
            let pre_loop_time = animation.pre_loop_time();
            let pre_loop_end = i64::from(total_time) + i64::from(pre_loop_time);
            if pre_loop_time < 0
                && time >= pre_loop_end
                && time >= loop_return_time
                && (time == pre_loop_end || time == loop_return_time)
            {
                self.current_time = 0;
                self.current = 0;
            }
        }
        self.element = self.current;
        self.shown_time = self.current_time;
    }

    /// Leaves the current element for the next whose time is above 0, or the last element of an
    /// action that never ends. Past the last element of an action that loops, it is one past the
    /// end. An action that never ends stays on its last element.
    fn move_on(&mut self, animation: &Animation) {
        let elements = animation.elements();
        let last = elements.len() - 1;
        let never_ends = animation.never_ends();
        if never_ends && self.current >= last {
            return;
        }
        self.current_time = 0;
        loop {
            self.current += 1;
            if (never_ends && self.current == last)
                || self.current >= elements.len()
                || elements[self.current].written_time > 0
            {
                break;
            }
        }
    }

    /// The index of the element shown.
    pub fn element(&self) -> usize {
        self.element
    }

    /// Whether the last step went back to the loop start.
    pub fn looped(&self) -> bool {
        self.looped
    }

    /// `AnimTime`: how far from its end, so 0 on the tick after its last, and above 0 for an
    /// animation that never ends.
    pub fn animation_time(&self, animation: &Animation) -> i32 {
        // Integers wrap here, rather than panic, for times summed to the ends of an `i32`.
        self.time.wrapping_sub(animation.total_time_or_never())
    }

    /// `AnimElemTime`: the ticks since the element `number`, from 1, started, or will start: the
    /// time less the element's start offset. `None` for an element it doesn't have, as documented.
    /// After a loop the time doesn't read the loop start's time again, so neither does this.
    pub fn element_time(&self, animation: &Animation, number: i32) -> Option<i32> {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        let element = animation.elements().get(index)?;
        Some(self.time.wrapping_sub(element.start_time))
    }

    /// `AnimElemNo`: the number, from 1, of the element shown `offset` ticks from now. `None`
    /// for a time before the animation started.
    ///
    /// Follows Ikemen-GO: it walks from the current element, adding or taking away elements'
    /// times, each below 0 counting as 0. Forward, past the last element it goes on from the
    /// loop start for as long as it takes; it stops on a last element of -1. Back, before the
    /// loop start (the first element, when the current one is before the loop start) it goes on
    /// back from the last element. A loop of no length ends the walk on the last element.
    pub fn element_number_at(&self, animation: &Animation, offset: i32) -> Option<i32> {
        let offset = i64::from(offset);
        if offset < -i64::from(self.time) {
            return None;
        }
        let index = if offset > 0 {
            self.element_after(animation, offset)
        } else {
            self.element_before(animation, offset)
        };
        Some(index as i32 + 1)
    }

    /// The element shown `offset` ticks from now, `offset` above 0.
    fn element_after(&self, animation: &Animation, offset: i64) -> usize {
        let elements = animation.elements();
        let last = elements.len() - 1;
        let mut left = offset + i64::from(self.current_time);
        for (index, element) in elements.iter().enumerate().skip(self.current.min(last)) {
            left -= counted_time(element);
            if left < 0 || (index == last && element.written_time == NEVER_ENDS) {
                return index;
            }
        }
        // Past the end, the loop plays for ever: whole loops change nothing.
        let looping = &elements[animation.loop_start()..];
        let loop_length: i64 = looping.iter().map(counted_time).sum();
        if loop_length == 0 {
            return last;
        }
        left %= loop_length;
        for (index, element) in looping.iter().enumerate() {
            left -= counted_time(element);
            if left < 0 {
                return animation.loop_start() + index;
            }
        }
        last
    }

    /// The element shown `offset` ticks from now, `offset` 0 or below.
    fn element_before(&self, animation: &Animation, offset: i64) -> usize {
        let elements = animation.elements();
        let last = elements.len() - 1;
        let mut index = self.current.min(last);
        let first = if index >= animation.loop_start() {
            animation.loop_start()
        } else {
            0
        };
        let wrapped_length: i64 = elements[first..].iter().map(counted_time).sum();
        let mut left = offset + i64::from(self.current_time);
        let mut wrapped = false;
        loop {
            if left >= 0 {
                return index;
            }
            if index == first {
                if wrapped {
                    // Back round the whole of it again: whole rounds change nothing.
                    if wrapped_length == 0 {
                        return last;
                    }
                    left += (-left - 1) / wrapped_length * wrapped_length;
                }
                wrapped = true;
                index = last;
            } else {
                index -= 1;
            }
            let element = &elements[index];
            left += counted_time(element);
            if wrapped && index == last && element.written_time == NEVER_ENDS {
                return index;
            }
        }
    }

    /// What to draw now, with interpolation applied.
    pub fn frame(&self, animation: &Animation) -> AnimationFrame {
        let elements = animation.elements();
        let current = &elements[self.element.min(elements.len() - 1)];
        let mut frame = AnimationFrame::from_element(current);
        let next_index = if self.element + 1 < elements.len() {
            self.element + 1
        } else {
            animation.loop_start()
        };
        let ElementDuration::Ticks(duration) = current.duration else {
            return frame;
        };
        if next_index == self.element || duration == 0 {
            return frame;
        }
        let next = &elements[next_index];
        let progress = self.shown_time as f32 / duration as f32;
        let mix = |from: f32, to: f32| from + (to - from) * progress;
        if next.interpolation.offset {
            frame.offset = current.offset.lerp(next.offset, progress);
        }
        if next.interpolation.scale {
            frame.scale = current.scale.lerp(next.scale, progress);
        }
        if next.interpolation.angle {
            frame.angle = mix(current.angle, next.angle);
        }
        if next.interpolation.blending {
            if let (
                Blending::Add {
                    source_weight: from_source,
                    destination_weight: from_destination,
                },
                Blending::Add {
                    source_weight: to_source,
                    destination_weight: to_destination,
                },
            ) = (current.blending, next.blending)
            {
                frame.blending = Blending::Add {
                    source_weight: mix(from_source as f32, to_source as f32) as u16,
                    destination_weight: mix(from_destination as f32, to_destination as f32) as u16,
                };
            }
        }
        frame
    }
}

/// The values of the shown element, ready to draw.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AnimationFrame {
    pub sprite: SpriteId,
    pub offset: Vec2,
    pub flip: Flip,
    pub blending: Blending,
    pub scale: Vec2,
    pub angle: f32,
}

impl AnimationFrame {
    /// A sprite shown as it is, as a frame: no offset, flip, blending, scale or turn of its own.
    pub fn still(sprite: SpriteId) -> Self {
        Self::from_element(&AnimationElement::still(sprite))
    }

    fn from_element(element: &AnimationElement) -> Self {
        Self {
            sprite: element.sprite,
            offset: element.offset,
            flip: element.flip,
            blending: element.blending,
            scale: element.scale,
            angle: element.angle,
        }
    }
}

/// The first element from `index` on whose time is above 0, or a last element of -1; the last
/// element when there is none.
fn first_shown_from(elements: &[AnimationElement], index: usize) -> usize {
    let last = elements.len() - 1;
    (index..elements.len())
        .find(|&found| {
            let written_time = elements[found].written_time;
            written_time > 0 || (found == last && written_time == NEVER_ENDS)
        })
        .unwrap_or(last)
}

/// The ticks an element counts for in a walk through the action's times: its time, or 0 for
/// one below 0.
fn counted_time(element: &AnimationElement) -> i64 {
    i64::from(element.written_time.max(0))
}
