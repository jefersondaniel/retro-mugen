//! [`FightSpritesView`]: what moves in a fight: what lies on the floor, the sprites sorted by
//! sprite priority, and what goes on top.

use engine::Renderer;
use mugen_config::{Config, MOST_EXPLODS, MOST_LAYERED_SPRITES, MOST_PROJECTILES};
use mugen_fight::{
    shadow_of, AfterImage, AfterImageShown, CastShadow, ChannelValues, Explod, ExplodAnimations, ExplodSpace,
    FightData, FightState, GameAnimation, PaletteColors, PaletteRemaps, PlayerLook, PlayerSlots, RunOrder, SpriteLook,
    SpritePlacement, FULL_CHANNEL, MOST_PLAYER_SLOTS, MOST_ROOT_PLAYERS, SIDE_COUNT,
};
use mugen_sprites::SpriteId;
use mugen_stages::CameraView;
use retro_mugen_game::FightResources;

use crate::images::{ScreenImages, SpriteTexture};
use crate::views::fight_sprite_cache::{EntrySlot, FightSpriteCache, SpriteKey, SpriteOwner};
use crate::views::item_colors::{grey_weights, SpriteColors};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::sprite_pool::{PoolSizes, ShownSprite, SpritePool};
use crate::views::turned_sprite::Perspective;
use crate::views::view_layers::ViewLayers;

/// What a darkening super pause multiplies every channel of the sprites by, but those of the
/// pausing player's palette family and what they make. Follows Ikemen-GO's default brightness
/// during a super pause: half.
const DARKENED_PLAYER: ChannelValues = [FULL_CHANNEL / 2; 3];

/// How many sprites a shadow lays on the floor at most: its darkening and its colour
/// ([`CastShadow`]).
const SPRITES_PER_SHADOW: usize = 2;

/// The most that can lie under every sorted sprite, whatever `mugen.cfg` gives the fight: each
/// player's reflection and shadow, the shadows of projectiles, then the shadows of explods with
/// the fight's actions made to show under the players, which share the explods' room.
const MOST_FLOOR_SPRITES: usize = MOST_PLAYER_SLOTS * FLOOR_SPRITES_PER_PLAYER
    + (MOST_ROOT_PLAYERS * MOST_PROJECTILES + MOST_EXPLODS) * SPRITES_PER_SHADOW;

/// Places in the order for each sprite priority: as many as a frame can draw sorted sprites, and
/// one for each player slot. At equal priority, what comes first draws over what follows.
/// Priorities reach as far as fits an engine depth over the floor's.
const ORDER_PLACES: i32 = (MOST_PLAYER_SLOTS + MOST_LAYERED_SPRITES) as i32;
const HIGHEST_PRIORITY: i32 = (i32::MAX - MOST_FLOOR_SPRITES as i32) / ORDER_PLACES - 1;
/// The depth of the first of what lies under the rest of its layer: of the shadows and
/// reflections on the floor's layer of their own, and of the actions `GameMakeAnim` shows under
/// the players on the layer of the sprites sorted on the stage. Follows Ikemen-GO: the floor lies
/// under the fight screen's first layer, and the sorted sprites over it, so the floor can't share
/// their layer, and a frame where the players move rebuilds both.
const FLOOR_FIRST_DEPTH: i32 = i32::MIN;

/// Effects a fight usually shows at once besides the players, explods and after-images, and the
/// sparks of its hits. A frame that shows more makes the items it lacks.
const USUAL_EFFECTS: usize = 6;
const USUAL_SPARKS: usize = 4;

/// The most that lies on the floor for each player: its reflection and its shadow.
const FLOOR_SPRITES_PER_PLAYER: usize = 1 + SPRITES_PER_SHADOW;
/// What usually does: its reflection and its shadow's darkening, as most shadows are black.
const USUAL_FLOOR_SPRITES_PER_PLAYER: usize = 2;

/// How many items each layer makes with the view, for what a fight usually shows at once, and
/// how many it can grow to, from the room `config` gives the fight. The floor holds both players'
/// reflections and shadows; the stage's sorted layer both players and the usual effects; on top,
/// a hit's sparks.
/// Effects on the screen are rare, so their layers start empty, which also keeps hidden items
/// from splitting the stage's layers that sort with theirs.
struct FightPools {
    floor: PoolSizes,
    sorted_stage: PoolSizes,
    sorted_screen: PoolSizes,
    on_top_stage: PoolSizes,
    on_top_screen: PoolSizes,
}

impl FightPools {
    fn of(config: &Config) -> Self {
        // The shadows of projectiles and of explods, each two sprites at most, and the fight's
        // actions under the players, which share the explods' room.
        let effect_shadows = MOST_ROOT_PLAYERS * config.projectile_maximum + config.explod_maximum;
        let floor = MOST_PLAYER_SLOTS * FLOOR_SPRITES_PER_PLAYER + effect_shadows * SPRITES_PER_SHADOW;
        // What lies under every sorted sprite, `floor`, is the most either layer holds under them:
        // the shadows and reflections on the floor's, `GameMakeAnim`'s actions on the sorted one.
        Self {
            floor: PoolSizes {
                initial: SIDE_COUNT * USUAL_FLOOR_SPRITES_PER_PLAYER,
                capacity: floor,
            },
            sorted_stage: PoolSizes {
                initial: SIDE_COUNT + USUAL_EFFECTS,
                capacity: floor + config.layered_sprite_maximum,
            },
            sorted_screen: PoolSizes {
                initial: 0,
                capacity: config.explod_maximum.min(config.layered_sprite_maximum),
            },
            on_top_stage: PoolSizes {
                initial: USUAL_SPARKS,
                // Explods and the fight's actions, which share their room.
                capacity: config.explod_maximum,
            },
            on_top_screen: PoolSizes {
                initial: 0,
                capacity: config.explod_maximum,
            },
        }
    }
}

/// Where a sprite sorted by priority goes: higher priorities over lower, and at equal ones
/// what comes first in that order, `place`, over what comes after. Those past the last place share
/// it, which takes a `mugen.cfg` with room for hundreds of after-images.
fn sorted_depth(sprite_priority: i32, place: usize) -> i32 {
    let priority = sprite_priority.clamp(-HIGHEST_PRIORITY, HIGHEST_PRIORITY);
    let last_place = ORDER_PLACES - 1;
    priority * ORDER_PLACES + last_place - place.min(last_place as usize) as i32
}

/// The places sorted sprites of equal priority take, the first over the rest. Follows Ikemen-GO:
///
/// 1. Projectiles, by the number of their root player, P1's first, then the ones fired earlier,
///    each before its own after-images.
/// 2. Players in the order they run their states, [`RunOrder`], so an attacker lies over one that
///    isn't attacking and the lower `ID` over the higher. Each comes after its own after-images,
///    which its lower priorities put under it all the same.
/// 3. Explods, the ones made earlier first, and the fight's dust among them.
///
/// Two parts are our own rule. Ikemen-GO draws players in the order the last tick ran them, which a
/// state doesn't keep. Here it is the order the next tick would run them in, worked out from the
/// state: it differs only on the tick a player starts or stops attacking or being hit, or a helper
/// is made, and a save holds nothing more for it. And Ikemen-GO puts explods made on one tick in
/// the order it stores their players in, where here they are in the order they were made.
struct SortedPlaces {
    /// The place of the first projectile of each root player, by its slot.
    projectiles: [usize; MOST_ROOT_PLAYERS],
    /// The place of each player's first after-image, by its slot. Its own follows them.
    players: [usize; MOST_PLAYER_SLOTS],
    explods: usize,
}

impl SortedPlaces {
    fn of(state: &FightState) -> Self {
        let players = &state.players;
        Self::work_out(
            players.root_count(),
            |root| players[root].player_number,
            RunOrder::of_everyone(players).turns().iter().map(|turn| turn.slot),
            |root| {
                let projectiles = players[root].projectiles.iter();
                projectiles
                    .map(|projectile| 1 + image_steps(state, projectile.after_image))
                    .sum()
            },
            |slot| image_steps(state, players[slot].after_image),
        )
    }

    /// The places of a fight of `root_count` root players, whose numbers `player_number` gives, and
    /// whose players come in `player_order`, by their slots. `projectile_sprites` gives how many
    /// places the projectiles of a root player and their after-images take, and `images` how many a
    /// player's after-images do.
    fn work_out(
        root_count: usize,
        player_number: impl Fn(usize) -> usize,
        player_order: impl Iterator<Item = usize>,
        projectile_sprites: impl Fn(usize) -> usize,
        images: impl Fn(usize) -> usize,
    ) -> Self {
        let mut places = Self {
            projectiles: [0; MOST_ROOT_PLAYERS],
            players: [0; MOST_PLAYER_SLOTS],
            explods: 0,
        };
        let mut roots: [usize; MOST_ROOT_PLAYERS] = std::array::from_fn(|slot| slot);
        let roots = &mut roots[..root_count];
        roots.sort_unstable_by_key(|&root| player_number(root));
        let mut next = 0;
        for &root in roots.iter() {
            places.projectiles[root] = next;
            next += projectile_sprites(root);
        }
        for slot in player_order {
            places.players[slot] = next;
            next += images(slot) + 1;
        }
        places.explods = next;
        places
    }
}

/// The most images the after-image an owner holds at `place` draws now.
fn image_steps(state: &FightState, place: Option<usize>) -> usize {
    state.after_images.get(place).map_or(0, AfterImage::steps)
}

/// The root players' slots, in the order their sprites are gathered: by slot.
fn roots_in_order(state: &FightState) -> impl Iterator<Item = usize> {
    0..state.players.root_count()
}

/// Every slot of `state` in use, in the order their sprites are gathered: by slot, the root
/// players' first.
fn slots_in_order(state: &FightState) -> impl Iterator<Item = usize> + '_ {
    (0..state.players.reach()).filter(|&slot| state.players[slot].in_use)
}

/// The colours of what each slot shows, from a palette effect.
type SlotColors = [PaletteColors; MOST_PLAYER_SLOTS];

/// Two layers whose sprites sort together: one on the stage, which moves with a shake, and one
/// on the screen, which doesn't.
pub(crate) struct SpriteLayers {
    pub(crate) stage: SpritePool,
    pub(crate) screen: SpritePool,
}

impl SpriteLayers {
    /// Two layers drawn over every layer made before, with pools of `stage_sizes` and
    /// `screen_sizes`, which show sprites turned in depth in `perspective`.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        stage_sizes: PoolSizes,
        screen_sizes: PoolSizes,
        perspective: Perspective,
    ) -> anyhow::Result<Self> {
        let placeholder = images.white(renderer)?;
        let grey = grey_weights()?;
        let stage_layer = view_layers.create_layer(renderer, priorities)?;
        let screen_layer = view_layers.create_layer_beside_last(renderer, priorities)?;
        Ok(Self {
            stage: SpritePool::create(renderer, stage_layer, stage_sizes, placeholder, grey, perspective)?,
            screen: SpritePool::create(renderer, screen_layer, screen_sizes, placeholder, grey, perspective)?,
        })
    }

    /// The layers for the sorted sprites, with room for what `config` lets a fight show.
    pub(crate) fn create_sorted(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        perspective: Perspective,
        config: &Config,
    ) -> anyhow::Result<Self> {
        let pools = FightPools::of(config);
        Self::create(
            renderer,
            images,
            view_layers,
            priorities,
            pools.sorted_stage,
            pools.sorted_screen,
            perspective,
        )
    }

    /// The layers for what goes on top, with room for what `config` lets a fight show.
    pub(crate) fn create_on_top(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        perspective: Perspective,
        config: &Config,
    ) -> anyhow::Result<Self> {
        let pools = FightPools::of(config);
        Self::create(
            renderer,
            images,
            view_layers,
            priorities,
            pools.on_top_stage,
            pools.on_top_screen,
            perspective,
        )
    }

    fn begin(&mut self) {
        self.stage.begin();
        self.screen.begin();
    }

    /// How many sprites both layers can show at once.
    fn capacity(&self) -> usize {
        self.stage.capacity() + self.screen.capacity()
    }

    fn finish(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.stage.finish(renderer)?;
        self.screen.finish(renderer)
    }
}

/// The floor's layer, drawn over every layer made before it: the shadows and reflections on the
/// stage, with room for what `config` lets a fight show, and with `leaned_shadows` meshes made
/// now: on a stage with an `xshear` that casts shadows, each root player's shadow is a mesh from
/// the first frame. It moves with the stage, as the sorted sprites on it do.
pub(crate) fn create_floor(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    view_layers: &mut ViewLayers,
    priorities: &mut LayerPriorities,
    perspective: Perspective,
    leaned_shadows: usize,
    config: &Config,
) -> anyhow::Result<SpritePool> {
    let placeholder = images.white(renderer)?;
    let layer = view_layers.create_layer(renderer, priorities)?;
    let sizes = FightPools::of(config).floor;
    let mut floor = SpritePool::create(renderer, layer, sizes, placeholder, grey_weights()?, perspective)?;
    floor.prepare_turned(renderer, leaned_shadows)?;
    Ok(floor)
}

/// Which of the fight's five pools a sprite goes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PoolChoice {
    Floor,
    SortedStage,
    SortedScreen,
    OnTopStage,
    OnTopScreen,
}

impl PoolChoice {
    fn sorted(space: ExplodSpace) -> Self {
        match space {
            ExplodSpace::Stage => Self::SortedStage,
            ExplodSpace::Screen => Self::SortedScreen,
        }
    }

    fn on_top(space: ExplodSpace) -> Self {
        match space {
            ExplodSpace::Stage => Self::OnTopStage,
            ExplodSpace::Screen => Self::OnTopScreen,
        }
    }
}

/// A sprite a frame asks to draw, before its image is found: every one is found before any is
/// drawn, so that making one never lets go of another the same frame draws.
#[derive(Clone, Copy)]
struct DrawRequest {
    key: SpriteKey,
    /// Where the cache found its entry this frame, if it knew it.
    found: Option<EntrySlot>,
    pool: PoolChoice,
    placement: SpritePlacement,
    colors: SpriteColors,
    depth: i32,
    /// Whether `LayeredSpriteMax` counts it: whether it is sorted by priority.
    layered: bool,
    /// Whether it is drawn.
    drawn: bool,
    texture: Option<SpriteTexture>,
}

/// What a frame asks to draw, in the order it is drawn, as it is gathered.
struct Requests<'a> {
    cache: &'a mut FightSpriteCache,
    list: &'a mut Vec<DrawRequest>,
    fight: &'a FightResources,
    /// What the fight's ticks read, made once a frame.
    data: &'a FightData<'a>,
    /// How the camera draws what is on the stage this frame.
    view: CameraView,
    floor: Floor,
    /// The places in the order sorted sprites take.
    places: SortedPlaces,
    /// The place in the order of the next sprite on top.
    next_on_top: usize,
}

impl Requests<'_> {
    /// `sprite` of the fight's character at `character`, in the palette `remaps` draw it in, or
    /// its player's when there are none to follow.
    fn of_character(
        &mut self,
        character: usize,
        sprite: SpriteId,
        remaps: Option<&PaletteRemaps>,
    ) -> anyhow::Result<Option<SpriteKey>> {
        self.cache.key(SpriteOwner::Character(character), sprite, remaps)
    }

    /// What an explod shows: from its character's sprites, or the fight's own effects.
    fn of_explod(
        &mut self,
        explod: &Explod,
        look: &SpriteLook,
        state: &FightState,
    ) -> anyhow::Result<Option<SpriteKey>> {
        let ExplodAnimations::Character(character) = explod.animations else {
            // The fight's own effects, in their own colours.
            return self.cache.key(SpriteOwner::Effects, look.sprite, None);
        };
        // With `ownpal`, the owner's later `RemapPal`s leave it alone: it shows with the remaps
        // it kept as it was made. Otherwise it follows those of whom it takes its colours from.
        let remaps = explod
            .kept_remaps
            .as_ref()
            .or_else(|| explod.colors_from(&state.players).map(|slot| remaps_of(state, slot)));
        self.of_character(character, look.sprite, remaps)
    }

    /// What one of the fight's actions `GameMakeAnim` made shows and where, if it shows anything.
    fn of_game_animation(&mut self, shown: &GameAnimation) -> anyhow::Result<Option<(SpriteKey, SpritePlacement)>> {
        let fight = self.fight;
        let Some(look) = shown.look(shown.animations(self.data), &self.view, &fight.player_space) else {
            return Ok(None);
        };
        let key = self.cache.key(SpriteOwner::Effects, look.sprite, None)?;
        Ok(key.map(|key| (key, look.placement)))
    }

    /// A part of a shadow, or a reflection, on the floor, over what was laid there before it.
    fn floor_sprite(&mut self, key: SpriteKey, placement: Option<SpritePlacement>, colors: SpriteColors) {
        if self.floor.shadows_hidden || self.floor.hidden {
            return;
        }
        let Some(placement) = placement else {
            return;
        };
        let depth = self.floor.next_depth;
        self.floor.next_depth += 1;
        self.push(key, PoolChoice::Floor, placement, colors, depth, false);
    }

    /// A shadow on the floor, if one is cast: its darkening, then its colour over it, as Ikemen-GO
    /// draws them.
    fn shadow(&mut self, key: SpriteKey, shadow: Option<CastShadow>) {
        let Some(shadow) = shadow else {
            return;
        };
        let colors = SpriteColors::Flat(shadow.color);
        self.floor_sprite(key, shadow.darkening, colors);
        self.floor_sprite(key, shadow.subtracting, colors);
    }

    /// The shadow on the floor of `explod`, which shows `key` drawn at `body`, if it casts one.
    /// Follows Ikemen-GO: an explod casts a shadow whenever its `shadow` values make a colour
    /// other than 0, drawn as [`shadow_of`] says, whatever layer its body is drawn on, in any
    /// space, and whether it shows its character's sprites or the fight's own.
    fn explod_shadow(&mut self, explod: &Explod, key: SpriteKey, body: &SpritePlacement) {
        let fight = self.fight;
        let shadow = shadow_of(
            body,
            &fight.stage,
            &self.view,
            &fight.player_space,
            explod.position.y,
            explod.shadow(),
        );
        self.shadow(key, shadow);
    }

    /// A sprite under every sorted sprite on the stage's layer, over what was laid there before
    /// it, and over the floor.
    fn under_sorted(&mut self, key: SpriteKey, placement: SpritePlacement, colors: PaletteColors) {
        let depth = self.floor.next_under_depth;
        self.floor.next_under_depth += 1;
        self.push(key, PoolChoice::SortedStage, placement, colors.into(), depth, false);
    }

    /// A sprite sorted by priority, at `place` in the order.
    fn sorted(
        &mut self,
        space: ExplodSpace,
        key: SpriteKey,
        placement: SpritePlacement,
        colors: PaletteColors,
        sprite_priority: i32,
        place: usize,
    ) {
        let depth = sorted_depth(sprite_priority, place);
        self.push(key, PoolChoice::sorted(space), placement, colors.into(), depth, true);
    }

    /// A sprite on top of every sorted one. Follows Ikemen-GO: what goes on top sorts by its
    /// priority among itself, what came first over what follows at equal priority.
    fn on_top(
        &mut self,
        space: ExplodSpace,
        key: SpriteKey,
        placement: SpritePlacement,
        colors: PaletteColors,
        sprite_priority: i32,
    ) {
        let depth = sorted_depth(sprite_priority, self.next_on_top);
        self.next_on_top += 1;
        self.push(key, PoolChoice::on_top(space), placement, colors.into(), depth, false);
    }

    fn push(
        &mut self,
        key: SpriteKey,
        pool: PoolChoice,
        placement: SpritePlacement,
        colors: SpriteColors,
        depth: i32,
        layered: bool,
    ) {
        self.list.push(DrawRequest {
            key,
            found: None,
            pool,
            placement,
            colors,
            depth,
            layered,
            drawn: false,
            texture: None,
        });
    }
}

/// Everything in a fight that moves: what the characters show, and what they and the fight
/// make. It keeps only what its items last showed, so a state a rollback restores shows like
/// any other.
pub(crate) struct FightSpritesView {
    pub(crate) characters: FightSpriteCache,
    /// The shadows and reflections, on a layer of their own under the fight screen's first.
    pub(crate) floor: SpritePool,
    pub(crate) sorted: SpriteLayers,
    pub(crate) on_top: SpriteLayers,
    /// What the frame asks to draw, kept from frame to frame so it allocates only when a frame
    /// asks for more than any before.
    requests: Vec<DrawRequest>,
    player_colors: PlayerColors,
    /// `LayeredSpriteMax`: the most sprites sorted by priority a frame draws.
    most_layered: usize,
}

impl FightSpritesView {
    /// The view of a fight's sprites, which draws at most `most_layered` sorted by priority on a
    /// frame.
    pub(crate) fn new(
        characters: FightSpriteCache,
        floor: SpritePool,
        sorted: SpriteLayers,
        on_top: SpriteLayers,
        most_layered: usize,
    ) -> Self {
        let capacity = floor.capacity() + sorted.capacity() + on_top.capacity();
        Self {
            characters,
            floor,
            sorted,
            on_top,
            requests: Vec::with_capacity(capacity),
            player_colors: PlayerColors::default(),
            most_layered,
        }
    }

    /// Shows what the state says: gathers what it draws, finds or makes each image, then hands
    /// them to the pools and lets the cache give back what is over its allowance. `data` is what
    /// `fight`'s ticks read.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        fight: &FightResources,
        data: &FightData,
        state: &FightState,
    ) -> anyhow::Result<()> {
        self.characters.begin_frame();
        self.requests.clear();
        let mut requests = Requests {
            cache: &mut self.characters,
            list: &mut self.requests,
            fight,
            data,
            view: state.camera_view(data),
            floor: Floor {
                next_depth: FLOOR_FIRST_DEPTH,
                next_under_depth: FLOOR_FIRST_DEPTH,
                hidden: state.colors.environment.is_on(),
                shadows_hidden: !state.shows_shadows(),
            },
            places: SortedPlaces::of(state),
            next_on_top: 0,
        };
        self.player_colors.update(state);
        let player_colors = &self.player_colors;
        request_players(&mut requests, state, player_colors)?;
        request_projectiles(&mut requests, state, player_colors)?;
        request_explods(&mut requests, state, player_colors)?;
        request_game_animations_under(&mut requests, state)?;
        request_after_images(&mut requests, state, player_colors)?;
        request_on_top(&mut requests, state, player_colors)?;
        find_images(renderer, &mut self.characters, &mut self.requests, self.most_layered)?;
        self.floor.begin();
        self.sorted.begin();
        self.on_top.begin();
        for request in self.requests.iter().filter(|request| request.drawn) {
            let Some(texture) = request.texture else {
                continue;
            };
            let pool = match request.pool {
                PoolChoice::Floor => &mut self.floor,
                PoolChoice::SortedStage => &mut self.sorted.stage,
                PoolChoice::SortedScreen => &mut self.sorted.screen,
                PoolChoice::OnTopStage => &mut self.on_top.stage,
                PoolChoice::OnTopScreen => &mut self.on_top.screen,
            };
            pool.show(
                renderer,
                ShownSprite {
                    texture,
                    placement: request.placement,
                    colors: request.colors,
                    depth: request.depth,
                },
            )?;
        }
        self.floor.finish(renderer)?;
        self.sorted.finish(renderer)?;
        self.on_top.finish(renderer)?;
        self.characters.end_frame(renderer)
    }
}

/// Decides which requests are drawn and finds their images.
///
/// Our own rule for `LayeredSpriteMax`, which the documentation names without saying what counts:
/// only the sprites sorted by priority count, not what lies on the floor or goes on top; one that
/// turns out to show nothing takes no place; once the most are drawn, those gathered after them
/// aren't. Every request is kept from being let go of first, so making one never lets go of
/// another the same frame draws.
fn find_images(
    renderer: &mut Renderer,
    cache: &mut FightSpriteCache,
    requests: &mut [DrawRequest],
    most_layered: usize,
) -> anyhow::Result<()> {
    for request in requests.iter_mut() {
        request.found = cache.protect(request.key);
    }
    let mut layered = 0;
    for request in requests.iter_mut() {
        if request.layered && layered >= most_layered {
            request.drawn = false;
            request.texture = None;
            continue;
        }
        request.texture = cache.texture(renderer, request.key, request.found)?;
        request.drawn = request.texture.is_some();
        if request.drawn && request.layered {
            layered += 1;
        }
    }
    Ok(())
}

/// The colours a player's palette effect gives what takes them, by slot, kept from frame to frame:
/// a frame works them out for the slots up to the fight's reach, and every slot past it has none.
/// A darkening super pause darkens them all but those of the pausing player's palette family.
struct PlayerColors {
    by_slot: SlotColors,
    /// The slots worked out on the last frame, past which every slot has none.
    reach: usize,
    /// Whether a super pause darkens on this frame.
    darkening: bool,
    /// By slot, whether the darkening leaves the player there, and what it makes, alone.
    left_alone: [bool; MOST_PLAYER_SLOTS],
}

impl Default for PlayerColors {
    fn default() -> Self {
        Self {
            by_slot: [PaletteColors::IDENTITY; MOST_PLAYER_SLOTS],
            reach: 0,
            darkening: false,
            left_alone: [false; MOST_PLAYER_SLOTS],
        }
    }
}

impl PlayerColors {
    /// Works out the colours of `state`'s players. A slot not in use has none.
    fn update(&mut self, state: &FightState) {
        let players = &state.players;
        self.work_out(
            players.reach(),
            state.pauses.darkened_by(),
            |slot| players[slot].in_use.then(|| players.palette_owner(slot)),
            |owner| players[owner].palette_effect.colors(),
        );
    }

    /// Works out the colours of the first `reach` slots while the player at `pausing`, if any,
    /// darkens the rest. `palette_owner` gives whose palette effects the player at a slot shows,
    /// `None` for a slot not in use, and `effect_colors` what that player's palette effect gives.
    ///
    /// Follows Ikemen-GO, which passes the pausing player's darkening along its `ownpal` family:
    /// up from it through each helper without `ownpal` to the first player with a palette of its
    /// own, a root player or a helper with `ownpal`, then down from there to every helper without
    /// `ownpal`. That player is the one whose palette effects they all show, so the family is the
    /// players with the pausing player's palette owner: a helper that pauses leaves its parent
    /// alone when it has no `ownpal`, and a root player that pauses leaves its helpers without one
    /// alone.
    fn work_out(
        &mut self,
        reach: usize,
        pausing: Option<usize>,
        palette_owner: impl Fn(usize) -> Option<usize>,
        effect_colors: impl Fn(usize) -> PaletteColors,
    ) {
        let family = pausing.and_then(&palette_owner);
        self.darkening = pausing.is_some();
        for slot in 0..reach {
            let owner = palette_owner(slot);
            self.left_alone[slot] = family.is_some() && owner == family;
            let colors = owner.map_or(PaletteColors::IDENTITY, &effect_colors);
            self.by_slot[slot] = self.darkened(colors, Some(slot));
        }
        let last_reach = self.reach.max(reach);
        self.by_slot[reach..last_reach].fill(PaletteColors::IDENTITY);
        self.left_alone[reach..last_reach].fill(false);
        self.reach = reach;
    }

    /// `colors` of what `owner` makes, or the fight itself for none, darkened unless a darkening
    /// leaves `owner` alone, as it does the pausing player's palette family.
    fn darkened(&self, colors: PaletteColors, owner: Option<usize>) -> PaletteColors {
        let left_alone = owner.is_some_and(|slot| self.left_alone[slot]);
        match self.darkening && !left_alone {
            true => colors.multiplied(DARKENED_PLAYER),
            false => colors,
        }
    }
}

/// The remaps that draw the player in `slot` and what it makes: its own, or for a helper without
/// `ownpal` its parent's, as its palette effects are.
fn remaps_of(state: &FightState, slot: usize) -> &PaletteRemaps {
    &state.players[state.players.palette_owner(slot)].palette_remaps
}

/// The colours of what a player makes: its owner's, or with its own palette none of its
/// owner's palette effects, only the darkening.
fn owned_colors(player_colors: &PlayerColors, owner: Option<usize>, own_palette: bool) -> PaletteColors {
    match (owner, own_palette) {
        (Some(owner), false) => player_colors.by_slot[owner],
        _ => player_colors.darkened(PaletteColors::IDENTITY, owner),
    }
}

/// The colours of an explod: those of the player it takes them from, its owner or whom it
/// follows; else those it kept, or none with its own palette; darkened as its owner is.
fn explod_colors(player_colors: &PlayerColors, explod: &Explod, players: &PlayerSlots) -> PaletteColors {
    if let Some(slot) = explod.colors_from(players) {
        return player_colors.by_slot[slot];
    }
    let colors = explod.kept_colors.unwrap_or(PaletteColors::IDENTITY);
    player_colors.darkened(colors, explod.owner_in(players))
}

/// What lies on the floor, on its own layer, and under every sorted sprite on the stage's.
struct Floor {
    /// The depth of the next shadow or reflection, on the floor's layer.
    next_depth: i32,
    /// The depth of the next sprite under every sorted one, on their layer.
    next_under_depth: i32,
    /// Whether nothing lies on the floor: an `EnvColor` hides shadows and reflections.
    hidden: bool,
    /// Whether `GlobalNoShadow` hides every shadow and reflection, of players, projectiles and
    /// explods.
    shadows_hidden: bool,
}

/// Every visible player's sprite, after its after-images in the order, and what it lays on the
/// floor. Follows Ikemen-GO: every reflection lies under every shadow, each in the order the
/// players come.
fn request_players(requests: &mut Requests, state: &FightState, player_colors: &PlayerColors) -> anyhow::Result<()> {
    let data = requests.data;
    let fight = requests.fight;
    // Each player's shadow, laid once every reflection is.
    let mut shadows: [Option<(SpriteKey, CastShadow)>; MOST_PLAYER_SLOTS] = [None; MOST_PLAYER_SLOTS];
    for slot in slots_in_order(state) {
        let player = &state.players[slot];
        if !player.is_visible() {
            continue;
        }
        let look = PlayerLook::new(
            player,
            data.characters.get(player.character),
            data.characters.get(player.animation_owner),
            &fight.stage,
            &requests.view,
            &fight.player_space,
        );
        let Some(key) = requests.of_character(player.character, look.sprite, Some(remaps_of(state, slot)))? else {
            continue;
        };
        let colors = player_colors.by_slot[slot];
        let place = requests.places.players[slot] + image_steps(state, player.after_image);
        requests.sorted(
            ExplodSpace::Stage,
            key,
            look.body,
            colors,
            player.sprite_priority,
            place,
        );
        if player.casts_shadow() {
            requests.floor_sprite(key, look.reflection, look.reflection_colors(colors).into());
            shadows[slot] = look.shadow.map(|shadow| (key, shadow));
        }
    }
    for (key, shadow) in shadows.into_iter().flatten() {
        requests.shadow(key, Some(shadow));
    }
    Ok(())
}

/// Every projectile's sprite and shadow, root by root, each root's in the order they were
/// fired.
fn request_projectiles(
    requests: &mut Requests,
    state: &FightState,
    player_colors: &PlayerColors,
) -> anyhow::Result<()> {
    let data = requests.data;
    let fight = requests.fight;
    for root in roots_in_order(state) {
        let player = &state.players[root];
        let mut next_place = requests.places.projectiles[root];
        for projectile in &player.projectiles {
            let place = next_place;
            next_place += 1 + image_steps(state, projectile.after_image);
            let owner = data.characters.get(projectile.animation_owner);
            let look = projectile.look(&owner.animations, &requests.view, &fight.player_space);
            // With `ownpal`, the remaps it kept as it was fired; else its player's now.
            let remaps = Some(
                projectile
                    .kept_remaps
                    .as_ref()
                    .unwrap_or_else(|| remaps_of(state, root)),
            );
            let Some(key) = requests.of_character(projectile.animation_owner, look.sprite, remaps)? else {
                continue;
            };
            let colors = owned_colors(player_colors, Some(root), projectile.own_palette);
            requests.sorted(
                ExplodSpace::Stage,
                key,
                look.placement,
                colors,
                projectile.sprite_priority,
                place,
            );
            let shadow = shadow_of(
                &look.placement,
                &fight.stage,
                &requests.view,
                &fight.player_space,
                projectile.position.y,
                projectile.shadow(),
            );
            requests.shadow(key, shadow);
        }
    }
    Ok(())
}

/// Explods that aren't on top, with their shadows ([`Requests::explod_shadow`]), in the fight's
/// order.
fn request_explods(requests: &mut Requests, state: &FightState, player_colors: &PlayerColors) -> anyhow::Result<()> {
    let data = requests.data;
    let fight = requests.fight;
    let first_place = requests.places.explods;
    let sorted = state.explods.iter().filter(|explod| !explod.on_top);
    for (index, explod) in sorted.enumerate() {
        let look = explod.look(explod.animation_file(data), &requests.view, &fight.player_space);
        let Some(key) = requests.of_explod(explod, &look, state)? else {
            continue;
        };
        let colors = explod_colors(player_colors, explod, &state.players);
        let place = first_place + index;
        requests.sorted(explod.space, key, look.placement, colors, explod.sprite_priority, place);
        requests.explod_shadow(explod, key, &look.placement);
    }
    Ok(())
}

/// After-images: each player's, by slot, then each projectile's, root by root.
fn request_after_images(
    requests: &mut Requests,
    state: &FightState,
    player_colors: &PlayerColors,
) -> anyhow::Result<()> {
    for slot in slots_in_order(state) {
        let player = &state.players[slot];
        if let Some(after_image) = state.after_images.get(player.after_image) {
            let first_place = requests.places.players[slot];
            for (index, image) in after_image.images(player.sprite_priority).enumerate() {
                request_after_image(requests, state, player_colors, slot, &image, first_place + index)?;
            }
        }
    }
    for root in roots_in_order(state) {
        let mut next_place = requests.places.projectiles[root];
        for projectile in &state.players[root].projectiles {
            let first_place = next_place + 1;
            next_place = first_place + image_steps(state, projectile.after_image);
            if let Some(after_image) = state.after_images.get(projectile.after_image) {
                for (index, image) in after_image.images(projectile.sprite_priority).enumerate() {
                    request_after_image(requests, state, player_colors, root, &image, first_place + index)?;
                }
            }
        }
    }
    Ok(())
}

/// One image of an after-image of the player in `slot` or of its projectile, at `place` in the
/// order, in that player's palette and the after-image's own colours, darkened as that player is.
fn request_after_image(
    requests: &mut Requests,
    state: &FightState,
    player_colors: &PlayerColors,
    slot: usize,
    image: &AfterImageShown,
    place: usize,
) -> anyhow::Result<()> {
    let record = &image.record;
    let owner = requests.data.characters.get(record.animation_owner);
    let mut look = record.look(owner, &requests.view, &requests.fight.player_space);
    if let Some(blending) = image.blending {
        look.placement.blending = blending;
    }
    let character = state.players[slot].character;
    let Some(key) = requests.of_character(character, look.sprite, Some(remaps_of(state, slot)))? else {
        return Ok(());
    };
    let colors = player_colors.darkened(image.colors, Some(slot));
    requests.sorted(
        ExplodSpace::Stage,
        key,
        look.placement,
        colors,
        image.sprite_priority,
        place,
    );
    Ok(())
}

/// The fight's actions `GameMakeAnim` made to show under the players. Follows Ikemen-GO: they lie
/// over every shadow and under every sorted sprite, the ones made earlier over the later, and show
/// over an `EnvColor` drawn under the players.
fn request_game_animations_under(requests: &mut Requests, state: &FightState) -> anyhow::Result<()> {
    let colors = darkened_unowned(state);
    for shown in state.game_animations.iter().rev().filter(|shown| shown.under) {
        if let Some((key, placement)) = requests.of_game_animation(shown)? {
            requests.under_sorted(key, placement, colors);
        }
    }
    Ok(())
}

/// The colours of what belongs to no player: darkened by any darkening super pause.
fn darkened_unowned(state: &FightState) -> PaletteColors {
    match state.pauses.darkened_by() {
        Some(_) => PaletteColors::IDENTITY.multiplied(DARKENED_PLAYER),
        None => PaletteColors::IDENTITY,
    }
}

/// What goes on top of the sorted sprites: explods, whose shadows still lie on the floor
/// ([`Requests::explod_shadow`]), and the fight's actions `GameMakeAnim` made not under the
/// players. At equal priority, the first of these goes over the rest. Follows Ikemen-GO:
///
/// 1. The explods made with `ontop`, the newest first, the other way round from explods that
///    aren't on top. Character authors describe that order too, though not as a sure one:
///    <https://w.atwiki.jp/mugencns/pages/259.html>
/// 2. What the fight makes itself, super pauses' charges and the sparks of hits, the ones made
///    earlier first. Sparks have the lowest priority.
/// 3. The fight's actions, of the lowest priority too, the ones made earlier first. Ikemen-GO
///    sorts them with the sparks by when each was made. A fight keeps them apart, so here they lie
///    under every spark, a simpler order of our own.
fn request_on_top(requests: &mut Requests, state: &FightState, player_colors: &PlayerColors) -> anyhow::Result<()> {
    let data = requests.data;
    let fight = requests.fight;
    let on_top = state.explods.iter().filter(|explod| explod.on_top);
    let made_with_on_top = on_top.clone().rev().filter(|explod| !explod.is_the_fights_own());
    for explod in made_with_on_top.chain(on_top.filter(|explod| explod.is_the_fights_own())) {
        let look = explod.look(explod.animation_file(data), &requests.view, &fight.player_space);
        let Some(key) = requests.of_explod(explod, &look, state)? else {
            continue;
        };
        let colors = explod_colors(player_colors, explod, &state.players);
        requests.on_top(explod.space, key, look.placement, colors, explod.sprite_priority);
        requests.explod_shadow(explod, key, &look.placement);
    }
    let unowned = darkened_unowned(state);
    for shown in state.game_animations.iter().filter(|shown| !shown.under) {
        if let Some((key, placement)) = requests.of_game_animation(shown)? {
            requests.on_top(ExplodSpace::Stage, key, placement, unowned, i32::MIN);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use engine::prelude::*;

    use super::*;

    #[test]
    fn a_higher_priority_draws_over_and_at_equal_ones_what_comes_first() {
        let last = ORDER_PLACES as usize - 1;
        assert!(sorted_depth(1, last) > sorted_depth(0, 0));
        assert!(sorted_depth(0, 0) > sorted_depth(0, 1));
        assert!(sorted_depth(-1, 0) < sorted_depth(0, last));
    }

    #[test]
    fn what_lies_under_the_sorted_sprites_on_their_layer_stays_under_every_one() {
        let last_floor_depth = FLOOR_FIRST_DEPTH + MOST_FLOOR_SPRITES as i32 - 1;
        assert!(last_floor_depth < sorted_depth(i32::MIN, ORDER_PLACES as usize - 1));
    }

    #[test]
    fn any_priority_fits_an_engine_depth() {
        assert!(sorted_depth(i32::MAX, 0) > sorted_depth(HIGHEST_PRIORITY - 1, 0));
        assert!(sorted_depth(i32::MIN, ORDER_PLACES as usize - 1) < sorted_depth(-HIGHEST_PRIORITY + 1, 0));
        assert!(
            sorted_depth(0, usize::MAX) > sorted_depth(-1, 0),
            "a place past the last stays in its priority"
        );
    }

    #[test]
    fn at_equal_priority_projectiles_go_over_players_and_players_over_explods() {
        // Four root players, whose slots hold the first side's two and then the second's, while
        // their numbers go from side to side, and a helper at slot 4. The player at slot 2 attacks.
        const NUMBERS: [usize; 4] = [1, 3, 2, 4];
        const PROJECTILE_SPRITES: [usize; 4] = [2, 1, 4, 0];
        const IMAGES: [usize; 5] = [0, 0, 3, 0, 1];
        let places = SortedPlaces::work_out(
            NUMBERS.len(),
            |root| NUMBERS[root],
            [2, 0, 1, 3, 4].into_iter(),
            |root| PROJECTILE_SPRITES[root],
            |slot| IMAGES[slot],
        );
        assert_eq!(places.projectiles, [0, 6, 2, 7], "by their root players' numbers");
        assert_eq!(places.players[..5], [11, 12, 7, 13, 14], "in the order they run");
        assert_eq!(places.explods, 16, "after the helper and its image");
    }

    /// A request for `image` of the fight's first character, counted by `LayeredSpriteMax`.
    fn request(cache: &mut FightSpriteCache, image: i32) -> DrawRequest {
        DrawRequest {
            key: crate::views::fight_sprite_cache::tests::key(cache, 0, image),
            found: None,
            pool: PoolChoice::SortedStage,
            placement: SpritePlacement {
                position: Vec2::ZERO,
                scale: Vec2::ONE,
                flip: mugen_animations::Flip::default(),
                angle: 0.0,
                blending: mugen_sprites::Blending::default(),
                depth_angles: Vec2::ZERO,
                shear: 0.0,
                scale_after_turn: Vec2::ONE,
            },
            colors: PaletteColors::IDENTITY.into(),
            depth: 0,
            layered: true,
            drawn: false,
            texture: None,
        }
    }

    #[test]
    fn a_sprite_that_shows_nothing_takes_no_place_of_the_layered_sprites() {
        use crate::views::fight_sprite_cache::tests::{cache_of, character, renderer, source_of, SMALL_SIDE};
        let mut renderer = renderer();
        let source = source_of(3, SMALL_SIDE, mugen_characters::CharacterPalettes::default());
        let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], u64::MAX);
        cache.begin_frame();
        // Image 7 isn't in the file; then three that are, with room for two.
        let mut requests: Vec<DrawRequest> = [7, 0, 1, 2].iter().map(|&image| request(&mut cache, image)).collect();
        // What goes on top isn't counted.
        let mut on_top = request(&mut cache, 2);
        on_top.layered = false;
        requests.push(on_top);
        find_images(&mut renderer, &mut cache, &mut requests, 2).unwrap();
        let drawn: Vec<bool> = requests.iter().map(|request| request.drawn).collect();
        assert_eq!(drawn, [false, true, true, false, true]);
        assert!(requests
            .iter()
            .all(|request| request.drawn == request.texture.is_some()));
    }

    /// Whose palette effects the player at each slot shows: root players at 0 and 1; at 2 a
    /// helper of 0 without `ownpal`; at 3 a helper of 2 with it; at 4 a helper of 3 without; at 5
    /// a helper of 0 with `ownpal`; and 6 not in use.
    const PALETTE_OWNERS: [Option<usize>; 7] = [Some(0), Some(1), Some(0), Some(3), Some(3), Some(5), None];

    /// The colours of the players of [`PALETTE_OWNERS`] while the player at `pausing` darkens the
    /// rest, each palette effect giving none.
    fn colors_while(pausing: Option<usize>) -> PlayerColors {
        let mut colors = PlayerColors::default();
        colors.work_out(
            PALETTE_OWNERS.len(),
            pausing,
            |slot| PALETTE_OWNERS[slot],
            |_| PaletteColors::IDENTITY,
        );
        colors
    }

    /// The slots of [`PALETTE_OWNERS`] whose players `colors` leaves undarkened.
    fn undarkened(colors: &PlayerColors) -> Vec<usize> {
        (0..PALETTE_OWNERS.len())
            .filter(|&slot| colors.by_slot[slot] == PaletteColors::IDENTITY)
            .collect()
    }

    #[test]
    fn a_darkening_leaves_the_pausing_players_palette_family_alone() {
        assert_eq!(
            undarkened(&colors_while(Some(0))),
            [0, 2],
            "a root player and its helper without ownpal, not those with it"
        );
        assert_eq!(
            undarkened(&colors_while(Some(2))),
            [0, 2],
            "a helper without ownpal and its parent"
        );
        assert_eq!(
            undarkened(&colors_while(Some(4))),
            [3, 4],
            "up to the first with ownpal"
        );
        assert_eq!(undarkened(&colors_while(Some(3))), [3, 4]);
        assert_eq!(undarkened(&colors_while(Some(5))), [5]);
        assert_eq!(undarkened(&colors_while(Some(1))), [1]);
        assert_eq!(undarkened(&colors_while(None)), [0, 1, 2, 3, 4, 5, 6], "no darkening");
    }

    #[test]
    fn what_a_player_makes_is_darkened_as_its_player_is() {
        let colors = colors_while(Some(2));
        let half = PaletteColors::IDENTITY.multiplied(DARKENED_PLAYER);
        assert_eq!(half.multiply, [FULL_CHANNEL / 2; 3]);
        assert_eq!(
            colors.darkened(PaletteColors::IDENTITY, Some(0)),
            PaletteColors::IDENTITY,
            "what the pausing helper's parent makes"
        );
        assert_eq!(colors.darkened(PaletteColors::IDENTITY, Some(3)), half);
        assert_eq!(colors.darkened(PaletteColors::IDENTITY, None), half, "the fight's own");
        assert_eq!(
            owned_colors(&colors, Some(0), true),
            PaletteColors::IDENTITY,
            "with its own palette, as its maker is"
        );
        assert_eq!(owned_colors(&colors, Some(1), true), half);
    }

    #[test]
    fn a_slot_past_the_reach_is_left_with_no_colours_and_out_of_the_family() {
        let mut colors = colors_while(Some(0));
        colors.work_out(2, Some(0), |slot| PALETTE_OWNERS[slot], |_| PaletteColors::IDENTITY);
        assert!(!colors.left_alone[2], "slot 2 is past the reach now");
        assert_eq!(colors.by_slot[3], PaletteColors::IDENTITY);
    }

    #[test]
    fn what_goes_on_top_sorts_by_priority_and_at_equal_ones_what_came_first() {
        assert!(sorted_depth(1, 5) > sorted_depth(0, 0));
        assert!(
            sorted_depth(i32::MIN, 0) < sorted_depth(0, 5),
            "GameMakeAnim's actions under the rest"
        );
    }

    #[test]
    fn a_black_shadow_draws_plain() {
        let black = SpriteColors::Flat(mugen_sprites::Color::BLACK);
        let colors = crate::views::item_colors::ItemColors::of(black, grey_weights().unwrap());
        assert_eq!(colors.color_mod, Color::rgb(0.0, 0.0, 0.0));
        assert!(colors.transform.is_identity());
    }
}
