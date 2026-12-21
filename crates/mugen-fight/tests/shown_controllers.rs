//! Controllers that change what a fight shows and not how it plays, on state code written here:
//! `Trans` and the `Angle` controllers, `GameMakeAnim`, `VictoryQuote`, and what `AssertSpecial`
//! hides of the stage and its music.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_animations::AnimationFile;
use mugen_geometry::{GameVector, Vec2};
use mugen_sprites::Blending;
use mugen_text::TextFile;

use synthetic_fight::Fight;

const PATIENCE: usize = 600;
/// Ticks after which what lasts is looked at again.
const LATER: usize = 30;

const STANDS: &str = "\
[Statedef -1]
[State 0, 1]
type = Null
trigger1 = 0
";

/// A standing state that runs `controllers` while the fight is on and `Var(0)` is 0.
fn while_on(controllers: &str) -> String {
    format!("[Statedef 0]\ntype = S\nctrl = 1\n{controllers}")
}

#[test]
fn trans_blends_for_the_ticks_it_runs() {
    let fight = Fight::new(
        &while_on(
            "[State 0, trans]\ntype = Trans\ntrigger1 = RoundState = 2 && Var(0) = 0\ntrans = addalpha\nalpha = 300, 64\n[State 0, once]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n",
        ),
        STANDS,
    );
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a trans", |state| {
        state.players[0].drawing.blending.is_some()
    });
    assert_eq!(
        state.players[0].drawing.blending,
        Some(Blending::Add {
            source_weight: 256,
            destination_weight: 64,
        })
    );
    fight.until(&mut state, 2, "the next tick", |_| true);
    assert_eq!(state.players[0].drawing.blending, None, "it lasts a tick");
}

#[test]
fn the_angle_is_kept_and_angle_draw_turns_and_scales_for_a_tick() {
    let fight = Fight::new(
        &while_on(
            "[State 0, set]\ntype = AngleSet\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = 10\n[State 0, add]\ntype = AngleAdd\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = 5\n[State 0, mul]\ntype = AngleMul\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = 2\n[State 0, draw]\ntype = AngleDraw\ntrigger1 = RoundState = 2 && Var(0) = 0\nscale = 99999, 2\n[State 0, once]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n",
        ),
        STANDS,
    );
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a turn", |state| state.players[0].drawing.turned);
    let drawing = state.players[0].drawing;
    assert_eq!(drawing.angle, 30.0);
    // Its scale as written, with no limit. Follows Ikemen-GO.
    assert_eq!(drawing.scale, Vec2::new(99999.0, 2.0));
    fight.until(&mut state, 2, "the next tick", |_| true);
    let drawing = state.players[0].drawing;
    assert!(!drawing.turned, "AngleDraw lasts a tick");
    assert_eq!(drawing.angle, 30.0, "the angle stays");
}

#[test]
fn a_victory_quote_is_kept_for_the_match() {
    let fight = Fight::new(
        &while_on("[State 0, quote]\ntype = VictoryQuote\ntrigger1 = Var(0) = 0\nvalue = 3\n[State 0, once]\ntype = VarSet\ntrigger1 = 1\nv = 0\nvalue = 1\n"),
        STANDS,
    );
    let mut state = fight.start();
    assert_eq!(state.players[0].victory_quote, mugen_fight::RANDOM_QUOTE);
    fight.until(&mut state, PATIENCE, "a quote", |state| {
        state.players[0].victory_quote == 3
    });
    let ticks = std::cell::Cell::new(0);
    fight.until(&mut state, LATER, "later", |_| {
        ticks.set(ticks.get() + 1);
        ticks.get() == LATER
    });
    assert_eq!(state.players[0].victory_quote, 3, "it stays");
}

/// An action of the fight's own, long enough to look at. The characters' units are the game's,
/// so `pos` is in game units.
const EFFECT_ACTION: i32 = 7;
const EFFECTS: &str = "\
[Begin Action 7]
0,0, 0,0, 20
";

#[test]
fn game_make_anim_shows_the_fights_action_by_the_player() {
    let mut fight = Fight::new(
        &while_on(
            "[State 0, anim]\ntype = GameMakeAnim\ntrigger1 = Var(0) = 0\nvalue = 7\npos = 10, -20\nunder = 1\n[State 0, once]\ntype = VarSet\ntrigger1 = 1\nv = 0\nvalue = 1\n",
        ),
        STANDS,
    );
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(EFFECTS));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an animation", |state| {
        !state.game_animations.is_empty()
    });
    let spark = state.game_animations[0];
    let player = &state.players[0];
    assert_eq!(spark.action, EFFECT_ACTION);
    assert!(spark.under);
    assert_eq!(spark.facing, player.facing);
    let offset = GameVector::new(10.0 * player.facing.sign() as f64, -20.0);
    assert_eq!(spark.position, player.position + player.draw_offset + offset);
}

/// `pos` counts from the player's axis moved by `Offset`, but not by the character's
/// `draw.offset`.
#[test]
fn game_make_anim_counts_from_the_axis_moved_by_offset_without_draw_offset() {
    let mut fight = Fight::new(
        &while_on(
            "[State 0, offset]\ntype = Offset\ntrigger1 = Var(0) = 0\nx = 6\ny = 4\n[State 0, anim]\ntype = GameMakeAnim\ntrigger1 = Var(0) = 0\nvalue = 7\npos = 10, -20\n[State 0, once]\ntype = VarSet\ntrigger1 = 1\nv = 0\nvalue = 1\n",
        ),
        STANDS,
    );
    fight.first.size.draw_offset = Vec2::new(3.0, 5.0);
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(EFFECTS));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an animation", |state| {
        !state.game_animations.is_empty()
    });
    let spark = state.game_animations[0];
    let player = &state.players[0];
    let forward = player.facing.sign() as f64;
    // `Offset` isn't turned by facing; `pos` is.
    let expected = player.position + GameVector::new(6.0 + 10.0 * forward, 4.0 - 20.0);
    assert_eq!(spark.position, expected);
}

/// Its action is found as it is made, so it shows from the tick it is made; one whose action the
/// fight's effects haven't is not made, and leaves its room of `ExplodMax` to an explod. Follows
/// Ikemen-GO.
#[test]
fn game_make_anim_shows_from_the_tick_it_is_made_and_one_without_an_action_takes_no_room() {
    const MISSING_ACTION: i32 = 99;
    let mut fight = Fight::new(
        &while_on(&format!(
            "[State 0, missing]\ntype = GameMakeAnim\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = {MISSING_ACTION}\n[State 0, explod]\ntype = Explod\ntrigger1 = RoundState = 2 && Var(0) = 0\nanim = 0\nremovetime = -1\n[State 0, found]\ntype = GameMakeAnim\ntrigger1 = RoundState = 2 && Var(0) = 1\nvalue = {EFFECT_ACTION}\n[State 0, count]\ntype = VarAdd\ntrigger1 = RoundState = 2 && Var(0) < 2\nv = 0\nvalue = 1\n"
        )),
        STANDS,
    );
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(EFFECTS));
    // Room for one explod or action of the fight's.
    let mut state = fight.start().with_rules(
        fight.data(),
        mugen_fight::FightRules {
            explod_maximum: 1,
            ..mugen_fight::FightRules::default()
        },
    );
    fight.until(&mut state, PATIENCE, "the first tick of the fight", |state| {
        state.players[0].cells[mugen_expressions::cell::FIRST_VARIABLE] == 1
    });
    assert!(state.game_animations.is_empty(), "the missing action makes nothing");
    assert_eq!(state.explods.len(), 1, "so the explod has the room");
    // With the room taken, the next one isn't made either.
    fight.until(&mut state, 1, "the next tick", |_| true);
    assert!(state.game_animations.is_empty());
    let mut fight = Fight::new(
        &while_on(&format!(
            "[State 0, anim]\ntype = GameMakeAnim\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = {EFFECT_ACTION}\n[State 0, once]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n"
        )),
        STANDS,
    );
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(EFFECTS));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an animation", |state| {
        !state.game_animations.is_empty()
    });
    let spark = state.game_animations[0];
    let data = fight.data();
    assert_eq!(
        spark.animation_index,
        spark.animations(&data).index_of(EFFECT_ACTION),
        "found as it is made, so it shows on that tick"
    );
}

/// What `GameMakeAnim` shows is one of its player's explods, with the `ID` 0: `NumExplod` counts it
/// and `RemoveExplod` takes it out. Follows Ikemen-GO.
#[test]
fn what_game_make_anim_shows_counts_as_an_explod_of_its_player() {
    for (removed, stays) in [("", false), ("id = 0\n", false), ("id = 3\n", true)] {
        let mut fight = Fight::new(
            &while_on(&format!(
                "[State 0, anim]\ntype = GameMakeAnim\ntrigger1 = RoundState = 2 && Var(0) = 0\nvalue = {EFFECT_ACTION}\n[State 0, count]\ntype = VarSet\ntrigger1 = Var(0) = 1\nv = 1\nvalue = NumExplod * 100 + NumExplod(0) * 10 + NumExplod(3)\n[State 0, remove]\ntype = RemoveExplod\ntrigger1 = Var(0) = 1\n{removed}[State 0, next]\ntype = VarAdd\ntrigger1 = RoundState = 2 && Var(0) < 2\nv = 0\nvalue = 1\n"
            )),
            STANDS,
        );
        fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(EFFECTS));
        let mut state = fight.start();
        let variable = |state: &mugen_fight::FightState, index: usize| {
            state.players[0].cells[mugen_expressions::cell::FIRST_VARIABLE + index]
        };
        fight.until(&mut state, PATIENCE, "the explods counted", |state| {
            variable(state, 0) == 2
        });
        assert_eq!(variable(&state, 1), 110, "one explod, whose ID is 0");
        assert_eq!(
            !state.game_animations.is_empty(),
            stays,
            "RemoveExplod with {removed:?}"
        );
    }
}

#[test]
fn trans_alpha_weights_add_and_add1() {
    for (mode, alpha, expected) in [("add", "64, 192", (64, 192)), ("add1", "64", (64, 128))] {
        let fight = Fight::new(
            &while_on(&format!(
                "[State 0, trans]\ntype = Trans\ntrigger1 = RoundState = 2\ntrans = {mode}\nalpha = {alpha}\n"
            )),
            STANDS,
        );
        let mut state = fight.start();
        fight.until(&mut state, PATIENCE, "a trans", |state| {
            state.players[0].drawing.blending.is_some()
        });
        assert_eq!(
            state.players[0].drawing.blending,
            Some(Blending::Add {
                source_weight: expected.0,
                destination_weight: expected.1,
            }),
            "{mode}"
        );
    }
}

#[test]
fn angle_draws_on_one_tick_multiply_their_scales() {
    let fight = Fight::new(
        &while_on(
            "[State 0, first]\ntype = AngleDraw\ntrigger1 = RoundState = 2\nscale = 2, 3\n[State 0, second]\ntype = AngleDraw\ntrigger1 = RoundState = 2\nscale = 4, 5\n",
        ),
        STANDS,
    );
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a turn", |state| state.players[0].drawing.turned);
    let scale = state.players[0].drawing.scale;
    assert_eq!((scale.x, scale.y), (8.0, 15.0));
}

#[test]
fn no_bg_no_fg_and_no_music_hide_the_stage_and_pause_its_music_while_asserted() {
    let fight = Fight::new(
        &while_on(
            "[State 0, hide]\ntype = AssertSpecial\ntrigger1 = RoundState = 2 && Var(0) = 0\nflag = NoBG\nflag2 = NoFG\nflag3 = NoMusic\n[State 0, once]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n",
        ),
        STANDS,
    );
    let mut state = fight.start();
    assert!(state.shows_background() && state.shows_foreground() && state.plays_music());
    fight.until(&mut state, PATIENCE, "asserted", |state| !state.shows_background());
    assert!(!state.shows_foreground());
    assert!(!state.plays_music());
    fight.until(&mut state, 2, "the next tick", |_| true);
    assert!(
        state.shows_background() && state.shows_foreground() && state.plays_music(),
        "for a tick"
    );
}
