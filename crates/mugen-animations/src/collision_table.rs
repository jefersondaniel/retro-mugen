//! [`CollisionTable`]: every element's `Clsn1` and `Clsn2` boxes, scaled and laid out flat for
//! hit checking.

use mugen_geometry::{IVec2, Vec2};

use crate::{AnimationFile, CollisionBox};

/// Where one element's boxes are in a [`CollisionTable`], and the box around each kind, which
/// rules a pair out with one test before its boxes are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ElementBoxes {
    first: u32,
    attack_count: u16,
    hurt_count: u16,
    /// Around every `Clsn1`. Meaningless when there are none.
    pub attack_bounds: CollisionBox,
    /// Around every `Clsn2`. Meaningless when there are none.
    pub hurt_bounds: CollisionBox,
}

impl ElementBoxes {
    pub fn has_attack(&self) -> bool {
        self.attack_count > 0
    }

    pub fn has_hurt(&self) -> bool {
        self.hurt_count > 0
    }
}

/// A character's boxes, in the units a fight tests them in.
///
/// Hit checking reads the boxes of the element each player shows, which is cold memory on every
/// tick. So they are in one array, each element's together and its attack boxes first, with a
/// record per element that says where they are. A player keeps where its action
/// starts here, so finding its element reads nothing else.
///
/// The boxes are scaled once, when the table is made, and kept in whole units: see
/// [`CollisionTable::new`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CollisionTable {
    /// Where each action's first element is, by the action's index in its file.
    first_elements: Vec<u32>,
    elements: Vec<ElementBoxes>,
    boxes: Vec<CollisionBox>,
}

impl CollisionTable {
    /// The boxes of every action of `animations`, multiplied by `factors` in x and y.
    ///
    /// Our own rule: Ikemen-GO keeps boxes in fractions and multiplies them by the character's
    /// scale each time it checks them. Here each edge is multiplied once, exactly (in 64 bits,
    /// which hold the product of any `f32` factor), and rounded to the nearest whole unit, a
    /// half away from 0: so an edge is never more than half a unit from Ikemen-GO's, and a box
    /// even about the axis stays even, whichever way its owner faces.
    pub fn new(animations: &AnimationFile, factors: Vec2) -> Self {
        let mut table = Self::default();
        for animation in animations.iter() {
            table.first_elements.push(table.elements.len() as u32);
            for element in animation.elements() {
                let first = table.boxes.len() as u32;
                table
                    .boxes
                    .extend(element.attack_boxes.iter().map(|found| scaled(found, factors)));
                let attack_end = table.boxes.len();
                table
                    .boxes
                    .extend(element.hurt_boxes.iter().map(|found| scaled(found, factors)));
                let attack = &table.boxes[first as usize..attack_end];
                let hurt = &table.boxes[attack_end..];
                table.elements.push(ElementBoxes {
                    first,
                    attack_count: attack.len() as u16,
                    hurt_count: hurt.len() as u16,
                    attack_bounds: bounds_of(attack),
                    hurt_bounds: bounds_of(hurt),
                });
            }
        }
        table
    }

    /// Where the action at `animation_index` of its file starts.
    pub fn first_element(&self, animation_index: usize) -> u32 {
        self.first_elements[animation_index]
    }

    /// An element, by where its action starts plus which of the action's it is.
    pub fn element(&self, index: u32) -> &ElementBoxes {
        &self.elements[index as usize]
    }

    /// `Clsn1`.
    pub fn attack_boxes(&self, element: &ElementBoxes) -> &[CollisionBox] {
        let first = element.first as usize;
        &self.boxes[first..first + element.attack_count as usize]
    }

    /// `Clsn2`.
    pub fn hurt_boxes(&self, element: &ElementBoxes) -> &[CollisionBox] {
        let first = element.first as usize + element.attack_count as usize;
        &self.boxes[first..first + element.hurt_count as usize]
    }
}

/// A box multiplied by `factors`, each edge rounded to the nearest whole unit. A factor below 0
/// swaps the edges, which stay ordered.
fn scaled(found: &CollisionBox, factors: Vec2) -> CollisionBox {
    // Past the ends of an `i32`, the cast keeps the nearest end.
    let edge = |value: i32, factor: f32| (f64::from(value) * f64::from(factor)).round() as i32;
    CollisionBox::between(
        IVec2::new(edge(found.top_left.x, factors.x), edge(found.top_left.y, factors.y)),
        IVec2::new(
            edge(found.bottom_right.x, factors.x),
            edge(found.bottom_right.y, factors.y),
        ),
    )
}

/// The box around `boxes`. An empty one when there are none.
fn bounds_of(boxes: &[CollisionBox]) -> CollisionBox {
    let Some((first, rest)) = boxes.split_first() else {
        return CollisionBox::between(IVec2::ZERO, IVec2::ZERO);
    };
    rest.iter().fold(*first, |bounds, found| CollisionBox {
        top_left: bounds.top_left.min(found.top_left),
        bottom_right: bounds.bottom_right.max(found.bottom_right),
    })
}
