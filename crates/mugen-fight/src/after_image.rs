//! [`AfterImage`]: what a player, or a projectile, showed a moment ago, drawn behind it in fading
//! colours, and [`AfterImages`], the fight's room for them.
//!
//! Each tick its owner runs, what it shows is written into a ring of up to 60 records, where it
//! was on the stage, so the images stay where they were. Every `framegap`th record is drawn,
//! each older one darker.
//!
//! A player has at most one at a time, and so has a projectile. They all take a place
//! among the fight's `AfterImageMax`, the first free one, and give it back once they end: a
//! player that runs out of time, a projectile that ends, a helper that goes. With none free,
//! nothing starts. Rollback copies the places like the rest of the fight.

use mugen_animations::AnimationState;
use mugen_characters::CharacterData;
use mugen_expressions::ExpressionId;
use mugen_geometry::{GameVector, Vec2};
use mugen_sprites::Blending;
use mugen_stages::{CameraView, PlayerSpace};
use mugen_states::{AfterImageParameters, CharacterStates, Transparency};

use crate::fight_tick::{FightTick, FightWorld};
use crate::palette_effect::{ChannelValues, PaletteColors, FULL_CHANNEL};
use crate::player_drawing::PlayerDrawing;
use crate::player_look::facing_turn;
use crate::{Facing, SpriteLook, SpritePlacement};

/// The most records an after-image keeps, `length`'s highest.
pub const AFTER_IMAGE_RECORDS: usize = 60;
/// The most images an after-image draws at once: one for each record it keeps, with a
/// `framegap` of 1.
pub const AFTER_IMAGES_SHOWN: usize = AFTER_IMAGE_RECORDS - 1;
/// `AfterImageMax` of the stock `mugen.cfg`: the most after-images a fight runs at once, unless
/// its [`FightRules`](crate::FightRules) say otherwise.
pub const AFTER_IMAGES_RUN: usize = 16;
/// `time` for an after-image that lasts until another replaces it. Any negative time written
/// reads as this. Follows Ikemen-GO.
const FOREVER: i32 = -1;
/// `time` that ends an after-image at once.
const ENDED: i32 = 0;
/// `AfterImageTime`'s `time` that ends the after-image at once, as 0 does: an after-image of one
/// tick draws nothing. Follows Ikemen-GO.
const TIME_THAT_ENDS: i32 = 1;
const DEFAULT_TIME: i32 = 1;
const DEFAULT_LENGTH: i32 = 20;
/// How far below its owner's sprite priority an image sorts: the newest this far, each older one
/// a step more. Follows Ikemen-GO.
const PRIORITY_BEHIND_OWNER: i32 = 2;
const DEFAULT_TIME_GAP: i32 = 1;
const DEFAULT_FRAME_GAP: i32 = 4;
const DEFAULT_BRIGHT: ChannelValues = [30, 30, 30];
const DEFAULT_CONTRAST: ChannelValues = [120, 120, 220];
const DEFAULT_ADD: ChannelValues = [10, 10, 25];
const DEFAULT_MULTIPLY: [f32; 3] = [0.65, 0.65, 0.75];

/// What its owner showed on one tick, where it was on the stage. It keeps nothing of the camera
/// or of a `Zoom` close-up: the view of when it is drawn places and sizes it, as it does
/// everything else on the stage, so a trail taken during a close-up stays lined up with its
/// owner. Our own rule, as no source says how the two meet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AfterImageRecord {
    /// Where its axis was, with where it was drawn from, in game units.
    pub position: GameVector,
    pub facing: Facing,
    pub animation_owner: usize,
    pub animation_index: usize,
    pub animation: AnimationState,
    pub sprite_priority: i32,
    /// Output pixels per pixel of its sprites, as its owner was drawn at: a player's or a
    /// helper's own `xscale` and `yscale`, a projectile's `projscale`.
    pub scale: Vec2,
    /// How `AngleDraw` turned and scaled it that tick, which its images keep.
    pub drawing: PlayerDrawing,
}

impl Default for AfterImageRecord {
    fn default() -> Self {
        Self {
            position: GameVector::ZERO,
            facing: Facing::default(),
            animation_owner: 0,
            animation_index: 0,
            animation: AnimationState::default(),
            sprite_priority: 0,
            scale: Vec2::ONE,
            drawing: PlayerDrawing::default(),
        }
    }
}

impl AfterImageRecord {
    /// What it showed, placed on the output as `view` sees it now, its close-up included, as its
    /// owner was: a frame of `animation_owner`'s actions, turned and scaled as `AngleDraw` drew
    /// it that tick. Its blending is its frame's: what `Trans` did to its owner isn't kept.
    pub fn look(&self, animation_owner: &CharacterData, view: &CameraView, space: &PlayerSpace) -> SpriteLook {
        let frame = self
            .animation
            .frame(animation_owner.animations.at(self.animation_index));
        let mut placement = SpritePlacement::of_frame(
            &frame,
            space.to_output(self.position, view),
            self.scale * view.scale,
            facing_turn(self.facing),
        );
        let drawing = self.drawing;
        if drawing.turned {
            placement.scale *= drawing.scale;
            // As its owner's was: mirrored for one facing left, and added to the frame's own.
            placement.angle += drawing.angle * self.facing.sign();
        }
        SpriteLook {
            sprite: frame.sprite,
            placement,
        }
    }
}

/// One image to draw: a record, with its colours and where it sorts among sprites.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AfterImageShown {
    pub record: AfterImageRecord,
    pub colors: PaletteColors,
    pub sprite_priority: i32,
    pub blending: Option<Blending>,
}

/// An after-image, running or not. One that doesn't run is a free place in the fight's room.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AfterImage {
    pub running: bool,
    /// Ticks whose records it draws, from its start, or [`FOREVER`].
    pub time: i32,
    /// Ticks it has recorded on, from its start or the last `AfterImageTime`. A hit pause that
    /// holds its owner holds it too.
    pub ticks: i32,
    pub length: usize,
    pub time_gap: i32,
    pub frame_gap: usize,
    pub color: i32,
    pub invert: bool,
    pub bright: ChannelValues,
    pub contrast: ChannelValues,
    pub post_bright: ChannelValues,
    pub add: ChannelValues,
    pub multiply: [f32; 3],
    /// `None` draws each image with its frame's own blending.
    pub blending: Option<Blending>,
    /// A ring of what it recorded, as many as it keeps ([`kept`](Self::kept)): only the first
    /// that many places are used, and only the newest `count` of them hold records of this run.
    records: [AfterImageRecord; AFTER_IMAGE_RECORDS],
    /// Where the next record goes, and how many there are.
    next: usize,
    count: usize,
    /// Ticks before the next record: one is taken on a tick it has none left, and it waits
    /// `timegap` ticks again. `AfterImageTime` leaves it as it is. Follows Ikemen-GO.
    rest: i32,
}

impl Default for AfterImage {
    fn default() -> Self {
        Self {
            running: false,
            time: DEFAULT_TIME,
            ticks: 0,
            length: DEFAULT_LENGTH as usize,
            time_gap: DEFAULT_TIME_GAP,
            frame_gap: DEFAULT_FRAME_GAP as usize,
            color: FULL_CHANNEL,
            invert: false,
            bright: DEFAULT_BRIGHT,
            contrast: DEFAULT_CONTRAST,
            post_bright: [0; 3],
            add: DEFAULT_ADD,
            multiply: DEFAULT_MULTIPLY,
            blending: None,
            records: [AfterImageRecord::default(); AFTER_IMAGE_RECORDS],
            next: 0,
            count: 0,
            rest: 0,
        }
    }
}

impl AfterImage {
    /// The records it keeps: one less than its length, so none, and nothing drawn, for
    /// a length of 1.
    fn kept(&self) -> usize {
        self.length.saturating_sub(1)
    }

    /// Whether it has ended: at once for a time of 0, and once the last record of its time has
    /// gone past what it draws. Follows Ikemen-GO.
    fn has_run_out(&self) -> bool {
        let drawn_for = self
            .time_gap
            .saturating_mul(self.length as i32)
            .saturating_add(self.time);
        self.time == ENDED || (self.time != FOREVER && self.ticks.saturating_add(1) >= drawn_for)
    }

    /// One tick of an owner that runs: it ends, or records what its owner shows. `hit_paused`
    /// says whether a hit pause holds its owner, which then neither records nor counts the tick.
    /// False once it has ended, when its place is free again.
    ///
    /// Follows Ikemen-GO: whether it has ended is asked first, then it records on one tick of
    /// every `timegap`, from its first, into a ring of what it keeps, and counts the tick.
    pub(crate) fn record(&mut self, shown: AfterImageRecord, hit_paused: bool) -> bool {
        if self.has_run_out() {
            self.running = false;
            return false;
        }
        if hit_paused {
            return true;
        }
        if self.rest <= 0 {
            let kept = self.kept();
            if kept > 0 {
                self.records[self.next] = shown;
                self.next = (self.next + 1) % kept;
                self.count = (self.count + 1).min(kept);
            }
            self.rest = self.time_gap;
        }
        self.rest -= 1;
        self.ticks = self.ticks.saturating_add(1);
        true
    }

    /// The record `age` records back from the newest, 0 being the newest. `age` is below
    /// `count`.
    fn record_at_age(&self, age: usize) -> &AfterImageRecord {
        let kept = self.kept();
        &self.records[(self.next + kept - 1 - age) % kept]
    }

    /// How many records back from the newest an image is drawn from, the image `step` steps from
    /// the newest: `framegap - 1` for the first, and `framegap` more for each after it.
    ///
    /// Follows Ikemen-GO for characters not written for Ikemen-GO itself, which it samples one
    /// record nearer the newest than its own: with `length` 12 and `framegap` 3, the records 2, 5
    /// and 8 back. Ikemen-GO calls it a bug it keeps for them; an author found the images it leaves:
    /// <https://github.com/ikemen-engine/Ikemen-GO/issues/1053>.
    fn age_of_step(&self, step: usize) -> usize {
        (step + 1) * self.frame_gap - 1
    }

    /// How many records back from the newest can ever be drawn: those up to the oldest image's,
    /// with as many records as it keeps. What is older will never be drawn again.
    fn drawable(&self) -> usize {
        let frame_gap = self.frame_gap.max(1);
        self.kept() / frame_gap * frame_gap
    }

    /// Whether the image drawn from the record `age` back from the newest is one its `time`
    /// draws: a time of n draws what its first n - 1 ticks recorded, and a negative one all.
    ///
    /// Follows Ikemen-GO's test, made as images are cued for drawing: the records its first n - 1
    /// ticks took, one every `timegap` ticks from tick 0 to tick n - 2, are the first
    /// (n - 2) / `timegap` + 1; and the record drawn is counted from the first as the ticks
    /// counted over `timegap`, less one more than its age.
    fn time_draws(&self, age: usize) -> bool {
        /// The last tick, numbered from 0, whose record a time draws is this many below it.
        const LAST_TICK_DRAWN_BELOW_TIME: i32 = 2;
        if self.time == FOREVER {
            return true;
        }
        let time_gap = self.time_gap.max(1);
        let records_drawn = (self.time - LAST_TICK_DRAWN_BELOW_TIME) / time_gap + 1;
        let record_number = self.ticks / time_gap - (age as i32 + 1);
        record_number < records_drawn
    }

    /// How many steps of `framegap` the records it holds have room for: the most images it draws
    /// now.
    pub fn steps(&self) -> usize {
        if self.running {
            self.count.min(self.kept()) / self.frame_gap.max(1)
        } else {
            0
        }
    }

    /// The images to draw now, newest first: the record `framegap - 1` before the newest, then
    /// every `framegap`th older one, leaving out those taken after its time ran out.
    /// `sprite_priority` is its owner's now. One that doesn't run draws nothing.
    ///
    /// Each image counts its step from the newest, those left out included: its colours are
    /// those of its step, and it sorts that many places further below its owner. Follows
    /// Ikemen-GO.
    ///
    /// Which images show is worked out here, from the ticks counted and `time`
    /// ([`time_draws`](Self::time_draws)): as many steps as the records it holds have room for,
    /// each one left out if its time doesn't draw it.
    pub fn images(&self, sprite_priority: i32) -> impl Iterator<Item = AfterImageShown> + '_ {
        (0..self.steps())
            .scan(None, move |newer: &mut Option<PaletteColors>, step| {
                let colors = match *newer {
                    None => self.newest_colors(),
                    Some(newer) => self.older_colors(newer, step as i32),
                };
                *newer = Some(colors);
                Some((step, colors))
            })
            .filter(move |&(step, _)| self.time_draws(self.age_of_step(step)))
            .map(move |(step, colors)| {
                let record = *self.record_at_age(self.age_of_step(step));
                AfterImageShown {
                    record,
                    colors,
                    sprite_priority: image_priority(record.sprite_priority, sprite_priority)
                        .saturating_sub(step as i32),
                    blending: self.blending,
                }
            })
    }

    /// The colours of the newest image: `palcolor`, `palinvertall`, then `palbright` added and
    /// `palcontrast` multiplied. Follows Ikemen-GO, whose palette effect has no add after its
    /// multiply: `palpostbright` is added to the next image on, not to this one.
    fn newest_colors(&self) -> PaletteColors {
        PaletteColors {
            add: self.bright,
            multiply: self.contrast,
            color: self.color.clamp(0, FULL_CHANNEL),
            invert: self.invert,
        }
    }

    /// The colours of the image at `step` from the newest, from those of the one before it:
    /// `paladd` added once more, with `palpostbright` on the first step, and `palmul` multiplied
    /// once more, cut to a whole number. Follows Ikemen-GO.
    fn older_colors(&self, newer: PaletteColors, step: i32) -> PaletteColors {
        const FIRST_OLDER_STEP: i32 = 1;
        let post_bright = if step == FIRST_OLDER_STEP {
            self.post_bright
        } else {
            [0; 3]
        };
        let mut colors = newer;
        for (channel, added) in colors.add.iter_mut().enumerate() {
            *added += self.add[channel] + post_bright[channel];
            colors.multiply[channel] = (colors.multiply[channel] as f32 * self.multiply[channel]) as i32;
        }
        colors
    }
}

/// Where an image taken at `recorded`, its owner's sprite priority then, sorts behind its owner
/// at `owner` now: [`PRIORITY_BEHIND_OWNER`] below what it was, and so as far below its owner
/// now when that would put it level with its owner or over it. Follows Ikemen-GO.
fn image_priority(recorded: i32, owner: i32) -> i32 {
    let behind = recorded.saturating_sub(PRIORITY_BEHIND_OWNER);
    if behind >= owner {
        owner.saturating_sub(PRIORITY_BEHIND_OWNER)
    } else {
        behind
    }
}

/// The fight's after-images: `AfterImageMax` places, each running for a player or a projectile
/// or free. The owners hold where theirs is; a place holds nothing of whose it is.
#[derive(PartialEq, Debug, Default)]
pub struct AfterImages {
    places: Vec<AfterImage>,
}

impl AfterImages {
    /// `count` free places, reserved now so that starting one allocates nothing.
    pub fn with_room(count: usize) -> Self {
        Self {
            places: vec![AfterImage::default(); count],
        }
    }

    /// How many places there are, running or not.
    pub fn room(&self) -> usize {
        self.places.len()
    }

    /// How many run.
    pub fn running_count(&self) -> usize {
        self.places.iter().filter(|place| place.running).count()
    }

    /// The after-image at `place`, which an owner holds, while it runs.
    pub fn get(&self, place: Option<usize>) -> Option<&AfterImage> {
        self.places.get(place?).filter(|after_image| after_image.running)
    }

    /// The first free place.
    fn free_place(&self) -> Option<usize> {
        self.places.iter().position(|place| !place.running)
    }

    /// Frees `place`, whose owner goes.
    pub(crate) fn release(&mut self, place: Option<usize>) {
        if let Some(after_image) = place.and_then(|place| self.places.get_mut(place)) {
            after_image.running = false;
        }
    }

    /// Frees the places `player` and its projectiles hold, as it goes or starts again.
    pub(crate) fn release_owned_by(&mut self, player: &mut crate::Player) {
        self.release(player.after_image.take());
        for projectile in player.projectiles.iter_mut() {
            self.release(projectile.after_image.take());
        }
    }

    /// Frees every place, as a round starts.
    pub(crate) fn release_all(&mut self) {
        for place in &mut self.places {
            place.running = false;
        }
    }

    /// Records what `shown` shows into `place`, if it runs, freeing it once it ends. Gives the
    /// place its owner keeps.
    fn record(&mut self, place: Option<usize>, shown: AfterImageRecord, hit_paused: bool) -> Option<usize> {
        let index = place?;
        let after_image = self.places.get_mut(index)?;
        after_image.record(shown, hit_paused).then_some(index)
    }
}

impl Clone for AfterImages {
    fn clone(&self) -> Self {
        Self {
            places: self.places.clone(),
        }
    }

    /// The same number of places, written over, allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        self.places.clone_from(&source.places);
    }
}

/// `trans` of an after-image, as the blending its images are drawn with: `none` opaque, `add`,
/// `add1` and `sub` as the docs say, and `addalpha`, with no `alpha` to read, the sprite whole
/// over nothing of what is behind it. `default`, and a `trans` left out, keep what each image's
/// frame says. Follows Ikemen-GO, where the docs make one left out opaque.
fn after_image_blending(transparency: Option<Transparency>) -> Option<Blending> {
    match transparency? {
        Transparency::Default => None,
        Transparency::None => Some(Blending::None),
        Transparency::Add => Some(Blending::ADD),
        Transparency::AddHalf => Some(Blending::ADD_HALF_DESTINATION),
        Transparency::AddAlpha => Some(Blending::ADD_ALPHA),
        Transparency::Subtract => Some(Blending::Subtract),
    }
}

/// An after-image's `time` as written: a negative one lasts until another replaces it.
fn after_image_time_of(written: i32) -> i32 {
    if written < 0 {
        FOREVER
    } else {
        written
    }
}

/// Whether a projectile's `afterimage.*` says anything, which gives it an after-image.
pub(crate) fn is_written(parameters: &AfterImageParameters) -> bool {
    *parameters != AfterImageParameters::default()
}

impl FightTick<'_> {
    fn after_image_int(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        id: Option<ExpressionId>,
        default: i32,
    ) -> i32 {
        id.map_or(default, |id| self.evaluate_int(slot, states, id))
    }

    fn after_image_channels(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        values: [Option<ExpressionId>; 3],
        default: ChannelValues,
    ) -> ChannelValues {
        std::array::from_fn(|channel| self.after_image_int(slot, states, values[channel], default[channel]))
    }

    /// What `parameters` start, as `slot` reads them: an `AfterImage`, or a projectile's
    /// `afterimage.*`.
    fn work_out_after_image(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &AfterImageParameters,
    ) -> AfterImage {
        let time = after_image_time_of(self.after_image_int(slot, states, parameters.time, DEFAULT_TIME));
        // One of 0 or below keeps no records, so draws nothing; one past the most keeps the
        // most. Follows Ikemen-GO.
        let length = self
            .after_image_int(slot, states, parameters.length, DEFAULT_LENGTH)
            .clamp(0, AFTER_IMAGE_RECORDS as i32);
        let time_gap = self
            .after_image_int(slot, states, parameters.time_gap, DEFAULT_TIME_GAP)
            .max(1);
        let frame_gap = match self.after_image_int(slot, states, parameters.frame_gap, DEFAULT_FRAME_GAP) {
            gap if gap < 1 => DEFAULT_FRAME_GAP,
            gap => gap,
        };
        // Red, green and blue, as Ikemen-GO reads `palbright`.
        let bright = self.after_image_channels(slot, states, parameters.palette_bright, DEFAULT_BRIGHT);
        let contrast = self.after_image_channels(slot, states, parameters.palette_contrast, DEFAULT_CONTRAST);
        let post_bright = self.after_image_channels(slot, states, parameters.palette_post_bright, [0; 3]);
        let add = self.after_image_channels(slot, states, parameters.palette_add, DEFAULT_ADD);
        let multiply = std::array::from_fn(|channel| {
            parameters.palette_multiply[channel].map_or(DEFAULT_MULTIPLY[channel], |value| {
                self.evaluate_float(slot, states, value) as f32
            })
        });
        let color = self.after_image_int(slot, states, parameters.palette_color, FULL_CHANNEL);
        let invert = self.after_image_int(slot, states, parameters.palette_invert_all, 0) != 0;
        AfterImage {
            running: true,
            time,
            ticks: 0,
            length: length as usize,
            time_gap,
            frame_gap: frame_gap as usize,
            color,
            invert,
            bright,
            contrast,
            post_bright,
            add,
            multiply,
            blending: after_image_blending(parameters.transparency),
            ..AfterImage::default()
        }
    }

    /// Starts `parameters` in `place`, or in the fight's first free place: where it runs, or
    /// `None` with none free.
    pub(crate) fn start_after_image_in(
        &mut self,
        place: Option<usize>,
        slot: usize,
        states: &CharacterStates,
        parameters: &AfterImageParameters,
    ) -> Option<usize> {
        let place = place
            .filter(|&place| self.world.after_images.get(Some(place)).is_some())
            .or_else(|| self.world.after_images.free_place())?;
        let after_image = self.work_out_after_image(slot, states, parameters);
        self.world.after_images.places[place] = after_image;
        Some(place)
    }

    /// `AfterImage`: starts again in its player's place, with what it says, or takes the first
    /// free one. With none free, nothing starts.
    pub(crate) fn start_after_image(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let parameters: AfterImageParameters = *states.after_image(index);
        let held = self.world.players[slot].after_image;
        let place = self.start_after_image_in(held, slot, states, &parameters);
        self.world.players[slot].after_image = place.or(held);
    }

    /// `AfterImageTime`: changes how long `slot`'s running after-image records for, counting
    /// again from now. A time of 1 ends it, as 0 does, and a negative one makes it last. With no
    /// after-image running, or no `time` written, it does nothing. Follows Ikemen-GO.
    pub(crate) fn after_image_time(&mut self, slot: usize, states: &CharacterStates, time: Option<ExpressionId>) {
        let Some(time) = time else {
            return;
        };
        let Some(place) = self.world.players[slot].after_image else {
            return;
        };
        if self.world.after_images.get(Some(place)).is_none() {
            return;
        }
        let written = self.evaluate_int(slot, states, time);
        let after_image = &mut self.world.after_images.places[place];
        after_image.time = match written {
            TIME_THAT_ENDS => ENDED,
            written => after_image_time_of(written),
        };
        after_image.ticks = 0;
    }

    /// Records each player that runs this tick, after its animation has stepped, and everyone's
    /// projectiles, and frees the places of those that end.
    pub(crate) fn record_after_images(&mut self, runs: &crate::player_slots::SlotFlags) {
        let world = &mut self.world;
        let game_width = world.data.game_width;
        for (slot, &running) in runs.iter().enumerate().take(world.players.reach()) {
            if !world.players[slot].in_use {
                continue;
            }
            world.record_projectile_after_images(slot);
            if !running {
                continue;
            }
            let player = &mut world.players[slot];
            // Most ticks have none, and the ring is too big to touch for nothing.
            if player.after_image.is_some() {
                let character = world.data.characters.get(player.character);
                let shown = AfterImageRecord {
                    position: player.position + player.draw_offset,
                    facing: player.facing,
                    animation_owner: player.animation_owner,
                    animation_index: player.animation_index,
                    animation: player.animation,
                    sprite_priority: player.sprite_priority,
                    scale: player.size.scale * character.local_scale_in(game_width).factor(),
                    drawing: player.drawing,
                };
                // A player's after-image records through its hit pause and counts on. Follows
                // Ikemen-GO, where `ignorehitpause`, which defaults to that, is its own key.
                let hit_paused = false;
                player.after_image = world.after_images.record(player.after_image, shown, hit_paused);
            }
        }
    }
}

impl FightWorld<'_> {
    /// Records `slot`'s projectiles that have an after-image and aren't held by a pause, whether
    /// or not it holds `slot`. Follows Ikemen-GO.
    fn record_projectile_after_images(&mut self, slot: usize) {
        let player = &mut self.players[slot];
        for projectile in player.projectiles.iter_mut() {
            if projectile.after_image.is_none() || projectile.is_held_by(&*self.pauses) {
                continue;
            }
            let shown = AfterImageRecord {
                position: projectile.position,
                facing: projectile.facing,
                animation_owner: projectile.animation_owner,
                animation_index: projectile.animation_index,
                animation: projectile.animation,
                sprite_priority: projectile.sprite_priority,
                scale: projectile.drawn_scale,
                drawing: PlayerDrawing::default(),
            };
            // Standing still from a hit, a projectile records nothing and its after-image's count
            // stands, though its action plays on. Follows Ikemen-GO.
            let hit_paused = projectile.hit_pause > 0;
            projectile.after_image = self.after_images.record(projectile.after_image, shown, hit_paused);
        }
    }
}

crate::digest_fields!(AfterImageRecord {
    position,
    facing,
    animation_owner,
    animation_index,
    animation,
    sprite_priority,
    scale,
    drawing,
});
/// A free place only as free: one starts again from nothing. One that runs with its records
/// that can still be drawn, newest first, and not where in the ring they are, what the places
/// past them still hold, or records too old for any image.
impl crate::StateDigest for AfterImage {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let Self {
            running,
            time,
            ticks,
            length,
            time_gap,
            frame_gap,
            color,
            invert,
            bright,
            contrast,
            post_bright,
            add,
            multiply,
            blending,
            records: _,
            next: _,
            count,
            rest,
        } = self;
        running.digest_into(hasher);
        if !running {
            return;
        }
        time.digest_into(hasher);
        ticks.digest_into(hasher);
        length.digest_into(hasher);
        time_gap.digest_into(hasher);
        frame_gap.digest_into(hasher);
        color.digest_into(hasher);
        invert.digest_into(hasher);
        bright.digest_into(hasher);
        contrast.digest_into(hasher);
        post_bright.digest_into(hasher);
        add.digest_into(hasher);
        multiply.digest_into(hasher);
        blending.digest_into(hasher);
        rest.digest_into(hasher);
        // The records newest first, as far back as can ever be drawn: not where in the ring they
        // are, what is past them, or what is older than any image goes back.
        let held = (*count).min(self.drawable());
        held.digest_into(hasher);
        for age in 0..held {
            self.record_at_age(age).digest_into(hasher);
        }
    }
}
crate::digest_fields!(AfterImages { places });

#[cfg(test)]
mod tests {
    use super::*;

    fn running(time: i32, length: usize, frame_gap: usize) -> AfterImage {
        AfterImage {
            running: true,
            time,
            length,
            frame_gap,
            ..AfterImage::default()
        }
    }

    fn at(x: i32) -> AfterImageRecord {
        AfterImageRecord {
            position: GameVector::new(x as f64, 0.0),
            ..AfterImageRecord::default()
        }
    }

    #[test]
    fn a_set_time_draws_what_its_first_ticks_recorded_then_ends() {
        // A time of 5 draws the records of its first four ticks; a length of 6 keeps five.
        let mut after_image = running(5, 6, 1);
        let mut drawn = Vec::new();
        for tick in 0..10 {
            assert!(after_image.record(at(tick), false), "tick {tick}");
            drawn.push(after_image.images(0).count());
        }
        assert_eq!(drawn, [1, 2, 3, 4, 4, 3, 2, 1, 0, 0]);
        // Its records have gone through what it keeps: it ends, and its place is free.
        assert!(!after_image.record(at(10), false));
        assert_eq!(after_image.images(0).count(), 0);
    }

    #[test]
    fn a_time_of_zero_ends_at_once_and_a_negative_one_lasts() {
        let mut ended = running(ENDED, 6, 1);
        assert!(!ended.record(at(0), false));
        let mut lasting = running(FOREVER, 3, 1);
        for tick in 0..100 {
            assert!(lasting.record(at(tick), false));
        }
        assert_eq!(lasting.images(0).count(), 2);
        assert_eq!(after_image_time_of(-5), FOREVER);
    }

    #[test]
    fn a_hit_pause_that_holds_its_owner_holds_its_count() {
        let mut after_image = running(FOREVER, 12, 1);
        after_image.record(at(0), false);
        after_image.record(at(1), true);
        assert_eq!((after_image.ticks, after_image.count), (1, 1));
        after_image.record(at(2), false);
        assert_eq!((after_image.ticks, after_image.count), (2, 2));
    }

    #[test]
    fn every_framegapth_record_shows_from_framegap_less_one() {
        let mut after_image = running(FOREVER, 12, 3);
        for tick in 0..20 {
            after_image.record(at(tick), false);
        }
        let ages: Vec<f64> = after_image
            .images(0)
            .map(|image| 19.0 - image.record.position.x)
            .collect();
        assert_eq!(ages, [2.0, 5.0, 8.0]);
    }

    #[test]
    fn a_length_of_one_keeps_nothing_to_draw() {
        // Its one record is always the oldest, which isn't drawn.
        let mut after_image = running(FOREVER, 1, 1);
        for tick in 0..5 {
            after_image.record(at(tick), false);
            assert_eq!(after_image.images(0).count(), 0);
        }
        let mut after_image = running(FOREVER, 2, 1);
        after_image.record(at(0), false);
        assert_eq!(after_image.images(0).count(), 1, "a length of 2 keeps one");
    }

    #[test]
    fn older_images_are_darker_and_sort_further_back() {
        let mut after_image = running(FOREVER, 12, 1);
        let owner_priority = 10;
        for tick in 0..3 {
            after_image.record(
                AfterImageRecord {
                    sprite_priority: owner_priority,
                    ..at(tick)
                },
                false,
            );
        }
        let images: Vec<AfterImageShown> = after_image.images(owner_priority).collect();
        assert_eq!(images[0].colors.add, [30, 30, 30]);
        assert_eq!(images[0].colors.multiply, [120, 120, 220]);
        // `paladd` once more, and `palmul` once, cut to whole numbers.
        assert_eq!(images[1].colors.add, [40, 40, 55]);
        assert_eq!(images[1].colors.multiply, [78, 78, 165]);
        assert_eq!(images[2].colors.multiply, [50, 50, 123]);
        let priorities: Vec<i32> = images.iter().map(|image| image.sprite_priority).collect();
        assert_eq!(priorities, [8, 7, 6]);
        assert_eq!(images[0].blending, None, "each frame's own");
    }

    #[test]
    fn post_bright_is_added_from_the_second_image_on() {
        let mut after_image = AfterImage {
            post_bright: [5, 6, 7],
            ..running(FOREVER, 12, 1)
        };
        for tick in 0..3 {
            after_image.record(at(tick), false);
        }
        let adds: Vec<ChannelValues> = after_image.images(0).map(|image| image.colors.add).collect();
        assert_eq!(adds, [[30, 30, 30], [45, 46, 62], [55, 56, 87]]);
    }

    #[test]
    fn an_image_left_out_still_counts_its_step() {
        // Recorded for one tick only, the newest records are left out, and the first drawn is
        // two steps back.
        let mut after_image = running(2, 12, 1);
        for tick in 0..3 {
            after_image.record(
                AfterImageRecord {
                    sprite_priority: 4,
                    ..at(tick)
                },
                false,
            );
        }
        let images: Vec<AfterImageShown> = after_image.images(4).collect();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].record.position.x, 0.0);
        assert_eq!(images[0].colors.add, [50, 50, 80]);
        assert_eq!(images[0].sprite_priority, 4 - PRIORITY_BEHIND_OWNER - 2);
    }

    #[test]
    fn a_timegap_above_one_records_every_timegapth_tick() {
        let mut after_image = AfterImage {
            time_gap: 3,
            ..running(FOREVER, 12, 1)
        };
        for tick in 0..7 {
            after_image.record(at(tick), false);
        }
        assert_eq!((after_image.ticks, after_image.count), (7, 3));
        let taken: Vec<f64> = after_image.images(0).map(|image| image.record.position.x).collect();
        assert_eq!(taken, [6.0, 3.0, 0.0], "on ticks 0, 3 and 6, the newest first");
    }

    fn digest_of(after_image: &AfterImage) -> u64 {
        let mut hasher = crate::state_digest::StateHasher::new();
        crate::state_digest::StateDigest::digest_into(after_image, &mut hasher);
        hasher.finish()
    }

    #[test]
    fn a_place_digests_as_free_when_released_and_by_what_it_can_draw_when_running() {
        // Released, whatever it still holds, it digests as a free place.
        let mut released = running(FOREVER, 6, 1);
        for tick in 0..4 {
            released.record(at(tick), false);
        }
        released.running = false;
        assert_eq!(digest_of(&released), digest_of(&AfterImage::default()));

        // Started again over what it held, only what it recorded since counts.
        let mut again = running(FOREVER, 6, 1);
        for tick in 0..4 {
            again.record(at(tick), false);
        }
        again.ticks = 0;
        again.count = 0;
        again.rest = 0;
        let mut fresh = running(FOREVER, 6, 1);
        for tick in 10..12 {
            again.record(at(tick), false);
            fresh.record(at(tick), false);
        }
        assert_ne!(again.next, fresh.next, "its ring goes on where it was");
        assert_eq!(digest_of(&again), digest_of(&fresh));

        // Two that draw the same digest the same: where in the ring their records are, and the
        // records too old for any image, count for nothing.
        let mut first = running(FOREVER, 12, 3);
        for tick in 0..20 {
            first.record(at(tick), false);
        }
        let kept = first.kept();
        let mut second = first;
        second.records[..kept].rotate_left(1);
        second.next = (first.next + kept - 1) % kept;
        second.records[kept] = at(99);
        let oldest_drawn = first.drawable();
        let past_every_image = (first.next + kept - 1 - oldest_drawn) % kept;
        second.records[(past_every_image + kept - 1) % kept] = at(-99);
        let drawn = |after_image: &AfterImage| -> Vec<AfterImageShown> { after_image.images(0).collect() };
        assert_eq!(drawn(&second), drawn(&first));
        assert_eq!(digest_of(&second), digest_of(&first));

        // What it can draw changes the digest.
        let mut other = first;
        other.record(at(50), false);
        assert_ne!(digest_of(&other), digest_of(&first));
    }

    #[test]
    fn an_image_never_sorts_level_with_its_owner_or_over_it() {
        assert_eq!(image_priority(10, 3), 1, "its owner went back");
        assert_eq!(image_priority(4, 3), 2, "below its owner as it was");
        assert_eq!(image_priority(0, 5), -2);
    }

    #[test]
    fn trans_left_out_or_default_keeps_the_frames_and_the_rest_fix_it() {
        assert_eq!(after_image_blending(None), None);
        assert_eq!(after_image_blending(Some(Transparency::Default)), None);
        assert_eq!(after_image_blending(Some(Transparency::None)), Some(Blending::None));
        assert_eq!(after_image_blending(Some(Transparency::Add)), Some(Blending::ADD));
        assert_eq!(
            after_image_blending(Some(Transparency::AddHalf)),
            Some(Blending::ADD_HALF_DESTINATION)
        );
        assert_eq!(
            after_image_blending(Some(Transparency::AddAlpha)),
            Some(Blending::ADD_ALPHA)
        );
        assert_eq!(
            after_image_blending(Some(Transparency::Subtract)),
            Some(Blending::Subtract)
        );
    }
}
