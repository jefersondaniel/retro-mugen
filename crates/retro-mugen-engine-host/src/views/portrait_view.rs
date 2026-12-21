//! [`FightPortraitsView`]: the portraits on the fight screen, `pN.face` of each root player and
//! `teammate.face` of each member waiting or knocked out, sprites of their characters' own or,
//! for a root player, one of its character's actions, or the sprite written beside an action its
//! character lacks.
//!
//! Each place has a picture for every member it can show, made once the characters' images are,
//! so a member coming in only changes which one is visible.

use std::sync::Arc;

use engine::Renderer;
use mugen_characters::CharacterData;
use mugen_elements::{ElementDefinition, ElementPicture, ElementType};
use mugen_fight::{FaceState, FightScreenDefinition, MatchScore, MOST_CHARACTERS};
use mugen_geometry::{CoordinateSpace, Vec2};
use mugen_sprites::SpriteId;

use crate::images::SpriteTexture;
use crate::views::element_view::{
    element_still_placement, fight_flip_pixel, PictureItem, PicturePlacement, FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::fight_screen_view::FightScreenLayers;
use crate::views::fight_sprite_cache::FightSpriteCache;
use crate::views::placed_item::PlacedItem;
use crate::views::sprite_shift::flip_shift;

/// Whom a place shows.
#[derive(Clone, Copy)]
enum PortraitOf {
    /// The root player at `slot`, of `side`, as the member of its team fighting now.
    Root { side: usize, slot: usize },
    /// The member at `place` in `side`'s row of teammates.
    Teammate { side: usize, place: usize },
}

/// A member's portrait in its place.
enum MemberPortrait {
    /// A sprite, placed once.
    Still(PlacedItem),
    /// An action of the member's character, from its own animations: it plays as the root
    /// player's face state steps it, each frame its character's sprite, and a blank frame hides
    /// it.
    Playing(PictureItem),
}

impl MemberPortrait {
    fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        match self {
            Self::Still(item) => item.set_visible(renderer, visible),
            // A blank frame keeps it hidden.
            Self::Playing(picture) => picture.set_visible(renderer, visible && picture.has_picture()),
        }
    }

    fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        match self {
            Self::Still(item) => {
                renderer.destroy_item(item.item)?;
                Ok(())
            }
            Self::Playing(picture) => picture.destroy(renderer),
        }
    }
}

impl PortraitOf {
    /// The sprite of the fight's character at `character` this place shows for the `spr` its
    /// element writes: that `spr` itself.
    ///
    /// Our own rule, after Ikemen-GO: Ikemen-GO looks a root player's face up through the sprites
    /// its character has remapped with `RemapSprite`, and a teammate's portrait as it is written.
    /// The fight here has no `RemapSprite`, so a character never has a sprite remapped and every
    /// place shows the `spr` written, whoever's it is.
    fn shown_sprite(self, _character: usize, sprite: SpriteId) -> SpriteId {
        sprite
    }

    /// The texture of the portrait `sprite` of the fight's character at `character` as this place
    /// shows it: a root player's face in the palette its character's remaps draw it in, a
    /// teammate's portrait in the palette its player chose. Follows Ikemen-GO, which draws a face
    /// through its character's remaps and a teammate's portrait in its player's palette.
    fn still_texture(self, textures: &FightSpriteCache, character: usize, sprite: SpriteId) -> Option<SpriteTexture> {
        match self {
            Self::Root { .. } => textures.face_texture(character, sprite),
            Self::Teammate { .. } => textures.portrait_texture(character, sprite),
        }
    }
}

/// Which of the places' pictures [`FightPortraitsView::make`] makes, in place of any they had.
#[derive(Clone, Copy)]
enum Remade {
    /// Every one.
    All,
    /// Those of the fight's character at this index, which has taken another character's place.
    Character(usize),
    /// The root players' faces that are sprites of the fight's character at this index, whose
    /// remaps changed the palette they show in.
    FacesOf(usize),
}

impl Remade {
    /// Whether it makes pictures of the fight's character at `character`, whose faces are then
    /// made in the palette they show in now.
    fn of_character(self, character: usize) -> bool {
        match self {
            Self::All => true,
            Self::Character(only) | Self::FacesOf(only) => only == character,
        }
    }

    /// Whether it makes the picture of the fight's character at `character` in a place for `of`
    /// whose element is `element`.
    fn includes(self, of: PortraitOf, element: &ElementType, character: usize) -> bool {
        self.of_character(character)
            && match self {
                Self::All | Self::Character(_) => true,
                Self::FacesOf(_) => matches!(of, PortraitOf::Root { .. }) && matches!(element, ElementType::Static(_)),
            }
    }
}

/// Where a portrait goes, and the pictures of those it can show.
struct PortraitPlace {
    element: ElementDefinition,
    anchor: Vec2,
    /// Its depth on its layer, kept as the fight screen was made, so it draws in order.
    depth: i32,
    of: PortraitOf,
    /// The fight's characters it can show, by member index.
    characters: Vec<usize>,
    /// Their pictures, by member index, once made.
    items: Vec<Option<MemberPortrait>>,
    /// The member shown, as last applied.
    shown: Option<usize>,
}

/// Every portrait of the fight screen.
pub(crate) struct FightPortraitsView {
    places: Vec<PortraitPlace>,
    /// Whether making them was tried: a character without the sprite shows none.
    tried: bool,
    /// What [`FightSpriteCache::face_revision`] said of each character when its faces were last
    /// made.
    applied_face_revisions: [u32; MOST_CHARACTERS],
}

/// What a fight's portraits are drawn from: its characters, by index, and the width of the
/// motif's `localcoord`, which each character's portrait is scaled to from its own.
#[derive(Clone, Copy)]
pub(crate) struct PortraitCharacters<'a> {
    pub(crate) characters: &'a [Arc<CharacterData>],
    pub(crate) local_width: u32,
}

impl FightPortraitsView {
    pub(crate) fn new() -> Self {
        Self {
            places: Vec::new(),
            tried: false,
            applied_face_revisions: [0; MOST_CHARACTERS],
        }
    }

    /// Keeps a place on its layer, at this point of the drawing, for `element` at `anchor`, the
    /// root player at `slot` of `side`, who can be any of `characters`, by member index.
    pub(crate) fn plan_root(
        &mut self,
        layers: &mut FightScreenLayers,
        element: &ElementDefinition,
        anchor: Vec2,
        side: usize,
        slot: usize,
        characters: Vec<usize>,
    ) {
        self.plan(layers, element, anchor, PortraitOf::Root { side, slot }, characters);
    }

    /// Keeps a place for the member at `place` in `side`'s row of teammates, whose team is
    /// `characters`, by member index. Only a sprite makes a teammate's portrait: one that is an
    /// action shows nothing.
    pub(crate) fn plan_teammate(
        &mut self,
        layers: &mut FightScreenLayers,
        element: &ElementDefinition,
        anchor: Vec2,
        side: usize,
        place: usize,
        characters: Vec<usize>,
    ) {
        let ElementType::Static(_) = element.element_type else {
            return;
        };
        self.plan(
            layers,
            element,
            anchor,
            PortraitOf::Teammate { side, place },
            characters,
        );
    }

    fn plan(
        &mut self,
        layers: &mut FightScreenLayers,
        element: &ElementDefinition,
        anchor: Vec2,
        of: PortraitOf,
        characters: Vec<usize>,
    ) {
        let (ElementType::Static(_) | ElementType::Animation(_)) = element.element_type else {
            return;
        };
        let Some(draw_layer) = layers.of(element) else {
            return;
        };
        self.places.push(PortraitPlace {
            element: element.clone(),
            anchor,
            depth: draw_layer.next_depth(),
            of,
            items: std::iter::repeat_with(|| None).take(characters.len()).collect(),
            characters,
            shown: None,
        });
    }

    /// Makes the portraits, once: each at the motif's scale over its character's `localcoord`,
    /// times the element's `scale`. A portrait shows in the palette its character's player
    /// chose, as the cache gives it, like the character's other sprites, and a root player's face
    /// that is a sprite through its character's remaps ([`PortraitOf::still_texture`]). Follows
    /// Ikemen-GO, whose faces share their player's palette.
    ///
    /// A portrait is seen straight on even when its element turns in depth, as every element
    /// of the fight screen's layouts is unless it asks otherwise. Follows Ikemen-GO.
    pub(crate) fn make_once(
        &mut self,
        renderer: &mut Renderer,
        layers: &mut FightScreenLayers,
        textures: &FightSpriteCache,
        fight: PortraitCharacters,
        space: CoordinateSpace,
    ) -> anyhow::Result<()> {
        if self.tried {
            return Ok(());
        }
        self.tried = true;
        self.make(renderer, layers, textures, fight, space, Remade::All)
    }

    /// Makes again the portraits of the fight's character at `character`, which has taken another
    /// character's place: survival's next member of the computer's team.
    pub(crate) fn make_again(
        &mut self,
        renderer: &mut Renderer,
        layers: &mut FightScreenLayers,
        textures: &FightSpriteCache,
        fight: PortraitCharacters,
        space: CoordinateSpace,
        character: usize,
    ) -> anyhow::Result<()> {
        if !self.tried {
            return Ok(());
        }
        self.make(renderer, layers, textures, fight, space, Remade::Character(character))
    }

    /// Makes again each root player's face whose palette has changed since it was made, which
    /// [`FightSpriteCache::face_revision`] tells: its character's remaps now draw it in another.
    /// Only on a change: each frame looks at one number a character.
    pub(crate) fn follow_face_palettes(
        &mut self,
        renderer: &mut Renderer,
        layers: &mut FightScreenLayers,
        textures: &FightSpriteCache,
        fight: PortraitCharacters,
        space: CoordinateSpace,
    ) -> anyhow::Result<()> {
        if !self.tried {
            return Ok(());
        }
        for character in 0..MOST_CHARACTERS {
            if self.applied_face_revisions[character] != textures.face_revision(character) {
                self.make(renderer, layers, textures, fight, space, Remade::FacesOf(character))?;
            }
        }
        Ok(())
    }

    /// Makes the portraits `remade` says, in place of any they had.
    fn make(
        &mut self,
        renderer: &mut Renderer,
        layers: &mut FightScreenLayers,
        textures: &FightSpriteCache,
        fight: PortraitCharacters,
        space: CoordinateSpace,
        remade: Remade,
    ) -> anyhow::Result<()> {
        for (character, applied) in self.applied_face_revisions.iter_mut().enumerate() {
            if remade.of_character(character) {
                *applied = textures.face_revision(character);
            }
        }
        for place in &mut self.places {
            let Some(layer) = layers.of(&place.element) else {
                continue;
            };
            let mut changed = false;
            for (item, &character) in place.items.iter_mut().zip(&place.characters) {
                if !remade.includes(place.of, &place.element.element_type, character) {
                    continue;
                }
                changed = true;
                if let Some(made) = item.take() {
                    made.destroy(renderer)?;
                }
                let character_width = fight.characters[character].local_size.width;
                let character_scale = fight.local_width as f32 / character_width.max(1) as f32;
                let scale = place.element.scale * space.scale * character_scale;
                let position = space.to_output(place.anchor + place.element.offset);
                *item = match place.element.element_type {
                    ElementType::Static(sprite) => {
                        let sprite = place.of.shown_sprite(character, sprite);
                        let Some(texture) = place.of.still_texture(textures, character, sprite) else {
                            continue;
                        };
                        // Follows Ikemen-GO: a fight screen's portrait flipped by its facing is
                        // drawn a unit of the screen further along each flipped axis. A portrait
                        // that plays an action moves so by its placement's `flip_pixel`.
                        let flip = place.element.flip;
                        let flipped = flip_shift(flip.horizontal, flip.vertical) * fight_flip_pixel(&space);
                        PlacedItem::create(
                            renderer,
                            layer.id,
                            place.depth,
                            &texture,
                            &element_still_placement(&place.element, position + flipped, scale),
                            None,
                            None,
                            false,
                        )?
                        .map(MemberPortrait::Still)
                    }
                    ElementType::Animation(_) => {
                        // Made from the first of the action's sprites the character has, so a
                        // blank first frame still leaves an item to show the later ones on. An
                        // action the character lacks shows the sprite written beside it, as any
                        // element does.
                        let texture = match place.element.picture_in(&fight.characters[character].animations) {
                            ElementPicture::Action(animation) => animation
                                .sprites()
                                .find_map(|sprite| textures.portrait_texture(character, sprite)),
                            ElementPicture::Still(sprite) => textures.portrait_texture(character, sprite),
                            ElementPicture::Nothing | ElementPicture::Text => None,
                        };
                        let Some(texture) = texture else {
                            continue;
                        };
                        let placement = PicturePlacement {
                            axis: position,
                            scale,
                            perspective: None,
                            // A portrait is the fight screen's: flipped, it moves as the fight
                            // screen's elements do.
                            flip_pixel: fight_flip_pixel(&space),
                            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
                            clip: None,
                        };
                        Some(MemberPortrait::Playing(PictureItem::create_at(
                            renderer,
                            layer.id,
                            place.depth,
                            &texture,
                            &place.element,
                            placement,
                        )?))
                    }
                    ElementType::None | ElementType::Text { .. } => None,
                };
            }
            // Made hidden: the next update shows the member fighting.
            if changed {
                place.shown = None;
            }
        }
        Ok(())
    }

    /// Shows in each place the member `score` says it shows now, when that changed, and a root
    /// player's portrait action at the frame its state in `faces`, by slot, is at.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        definition: &FightScreenDefinition,
        score: &MatchScore,
        faces: &[FaceState],
        textures: &FightSpriteCache,
        characters: &[Arc<CharacterData>],
    ) -> anyhow::Result<()> {
        for place in &mut self.places {
            let member = match place.of {
                PortraitOf::Root { side, .. } => Some(score.teams[side].fighting_member()),
                PortraitOf::Teammate { side, place } => definition.teammates[side]
                    .places(&score.teams[side])
                    .nth(place)
                    .map(|teammate| teammate.member),
            };
            if let (PortraitOf::Root { slot, .. }, Some(member)) = (place.of, member) {
                if let Some(Some(MemberPortrait::Playing(picture))) = place.items.get_mut(member) {
                    let character = place.characters[member];
                    let frame = faces.get(slot).and_then(|face| {
                        place
                            .element
                            .animation_frame(&characters[character].animations, &face.portrait)
                    });
                    if let Some(frame) = frame {
                        if !picture.is_showing(&frame) {
                            // Hidden while another member shows: the visibility below shows it.
                            let visible = place.shown == Some(member);
                            picture.show_texture(
                                renderer,
                                frame,
                                textures.portrait_texture(character, frame.sprite),
                                visible,
                            )?;
                        }
                    }
                }
            }
            if place.shown == member {
                continue;
            }
            for (index, item) in place.items.iter().enumerate() {
                let Some(item) = item else {
                    continue;
                };
                let visible = Some(index) == member;
                if visible || Some(index) == place.shown {
                    item.set_visible(renderer, visible)?;
                }
            }
            place.shown = member;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "portrait_view_tests.rs"]
mod tests;
