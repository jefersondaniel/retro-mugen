# mugen-ai: the engine's computer players

This crate is the computer opponent of the game. One computer player can play any
character, from that character's own files: nobody writes a script for a character, and a
character's own AI code, if it has some, is never run. It presses the same buttons a person
presses, it sees the fight a little late, as a person does, and while it plays it learns the
person in front of it.

This page explains how it thinks, for players, character authors and new contributors. It
assumes you know fighting games a little. Words in *italics* the first time are in the
[glossary](#glossary) at the end.

A fight runs at 60 *ticks* a second. Times below are given in ticks, and in seconds where
that helps.

## What is fair and what isn't

The fight knows nothing of the computer: it asks a
[`ButtonSource`](../mugen-fight/src/button_source.rs) for the buttons of the players no
person holds, and this crate's [`ComputerSeats`](src/computer_seat.rs) answer, lent each tick
the brief of each of the fight's characters, which is kept once beside its catalog
([`character_briefs.rs`](src/character_briefs.rs)). A seat reads
the whole fight, but only to translate it: on every tick it builds a [`Sight`](src/sight.rs)
of what a person in front of the screen could know, and the computer player decides on that
alone and hands back the buttons it holds. What isn't in the sight, such as the buttons the
opponent holds or has buffered, it cannot use. Fairness is the shape of that translation,
not a promise kept by good behaviour.

**What it sees of its opponent**, as the screen shows it:

- where the body is, how it moves, which way it faces, whether it stands, crouches or is in
  the air, whether it attacks or is being hit;
- the number of the state it is in and how long it has been in it: the character's files use
  that number as a name for what the body is doing;
- its collision boxes: those that can be hit, and those it hits with on that tick;
- what else of the other side can hit: projectiles in flight, helpers that attack, up to six
  of them, nearest first (`HAZARDS_SEEN`);
- the life bars, the power bar as finely as the bar is drawn, and the round's timer;
- who plays it: a person, or the computer at which level. A person knows whom they chose to
  fight.

These are values of the fight that stand for something visible. They are read from the fight,
not from the picture: a body or a projectile that is in play is seen where it is, even on a
tick when its character draws nothing there.

**It sees all of that late.** Every enemy is read from a short memory of the last ticks
([`DelayedSights`](src/delayed_sights.rs)), as many ticks late as its level says: 30 ticks
(half a second) at level 1, 15 ticks (a quarter of a second) at level 8. A quick attack that
lands sooner than that can't be reacted to. It can only be expected.

**Its own body** it knows on the tick it changes, as anyone who plays knows whether they are
crouching. But something that happens to it without its buttons asking (its move touching,
being hit, being knocked off its feet) is there to choose by only as late as its level reacts
([`OwnEvents`](src/own_events.rs)). Nobody chooses their next move on the very tick a hit lands.
After a hit it waits for the oldest hit it hasn't answered yet, not for the last: a choice made
once that one is known answers every hit up to then, so hits in a steady rhythm no longer keep
it from choosing, and no choice comes sooner than its level's delay after the hit that earned it.

**What it never reads**, and why:

| Never read | Why |
|---|---|
| The opponent's buttons and commands | Reading inputs would let it answer a move before the move is visible. |
| The characters' hidden variables, its opponent's or its own | A person can't see them. (It is told which of its own character's *modes* it is in, as someone playing knows that their character flies; whether a flag its character set by who plays is set, as someone playing knows the mode they chose; how many of its own helpers and shots are out, as the screen shows them; and which of its own character's press markers are out and how long its own hit pause lasts, as someone playing knows which buttons they just pressed: see [Not starting the same attack a third time](#not-starting-the-same-attack-a-third-time).) |
| The fight's random numbers | It draws from a generator of its own, started from the fight's seed, so its draws never change what the fight draws. |
| A copy of the fight to try things in | It decides from a model of the fight, not by rehearsing the future. (A measuring harness can copy a fight to judge the model from outside; no game does.) |

It does know its opponent's character the way a player who has studied it does: the moves
its files describe, measured by the same rehearsal as its own
([Before the fight](#before-the-fight-what-it-knows-of-a-character)).

**No secret advantages.** A level never touches life, damage, power or physics
([`Difficulty`](src/difficulty.rs)). Its buttons go into the character's commands as a
person's do, and its hands can get a motion wrong. A level is harder or easier only through
limits a person has too: how late it sees, how often it decides, how sure its hands are, how
often it thinks of attacking or defending.

## Before the fight: what it knows of a character

**The move catalog.** Before a fight, each character's files (its commands, states and
animations) are read into a move catalog, in the `mugen-characters` crate
([`move_catalog.rs`](../mugen-characters/src/move_catalog.rs)). Each move gets the buttons
that enter it, the states it can be made from, the power it costs, and, for attacks, a
profile: *start-up*, active ticks, *recovery*, reach, damage, and whether it can be guarded
standing, crouching or in the air. The catalog also works out what one press really comes out as, from
the order the command file checks its entries in
([`press_entries.rs`](../mugen-characters/src/press_entries.rs)), so that a press that may
make another attack than the one meant is known before it is pressed. What the files don't
say is marked unknown, never filled with a guess that looks like a fact.

**What each way into a move asks of the fight.** A move may have several ways in, and a way may
ask what only the fight answers: who plays each side (a game may keep a move for people alone),
a flag its character set once by who plays, how many helpers or shots of its own are out, or
that the opponent be in a certain state. These are read once, at load
([`way_conditions.rs`](../mugen-characters/src/way_conditions.rs)), and every press the computer
makes asks one verdict of them ([`way_verdicts.rs`](src/way_verdicts.rs)): impossible in this
fight, available (now or not), or unresolved. A way that asks of the opponent's state is
available only while the body the fight asks it of is seen in it, as late as the level sees:
`enemy, StateNo` asks the enemy's own body, and `P2StateNo` the body the fight has the player face,
which may be a helper standing in for the enemy. A way
that reads something its files show to be written by who plays, where nothing the computer sees
settles it, is never pressed. Anything else the files leave unread, its own height or life, or
the opponent's hidden variables, is left to the rehearsal's proof and to trying, as a person
presses a move and sees whether it comes out: the character's own trigger reads the opponent,
not the computer.

**The rehearsal.** Files are often silent and sometimes wrong. So each character tries its
moves once in each run of the game, before its first fight, in a private fight nobody sees
([`rehearsal.rs`](src/rehearsal.rs)): against a copy of itself, on a flat
empty stage, where nobody is knocked out, the timer stands and power starts full. It walks,
crouches and jumps, then enters each move with real buttons and writes down what happened:
when the hit boxes came out and how far they reached, counting only the ticks the fight would
let them hit (a state that keeps its attack on but makes its player idle hits nothing, however
its boxes touch, so a move that is idle whenever its boxes are out is kept with what its files
say, the rest marked unknown), when its body was free again, what the
hit took, whether it could be guarded standing or crouching, and where each projectile flew,
tick by tick. Measured numbers replace the files' numbers. It runs on background workers while
the fight loads, within fixed allowances so that every host measures the same moves
(`REHEARSAL_PLAYER_TICKS` 79,000 ticks, counted once for every player and helper, plus
`MODE_PLAYER_TICKS` 20,000 and `PROBE_PLAYER_TICKS` 15,000 for the two steps below). Plain
attacks go first, so a very large character cut short still has them.

- **Moves found by pressing.** Some characters read their own motions through a helper, and no
  reading of their files says which buttons make those moves. For them the rehearsal presses
  a short list as a person would (each button alone and with forward or back, quarter circles,
  the command file's own motions), and keeps a move only when that press makes it and every
  press with something left out doesn't
  ([`probed_moves.rs`](../mugen-characters/src/probed_moves.rs)).
- **Modes.** A move that leaves the character flying, transformed or in a stance is looked
  into: what each held direction does, which moves come out, how hard they hit, how long it
  lasts. It is kept as a *mode* only if something changed for whoever plays it
  ([`move_mode.rs`](../mugen-characters/src/move_mode.rs)).
- **Jump-ins.** Once the rest is done, each air move a plain forward jump can make is pressed
  by the computer's own hands at a few ticks of that jump, from standing, from a walk forward
  and just out of a run, against nobody, and its hit boxes are kept tick by tick while it can
  hit ([`jump_in_facts.rs`](../mugen-characters/src/jump_in_facts.rs),
  [`jump_in_probe.rs`](src/rehearsal/jump_in_probe.rs)). The body the character
  stands ready in is kept too.
- **Landings.** Each plain jump (up, forward, back) and each air move made on a jump up is
  landed, and the ticks from touchdown until the character could guard crouching, and until
  it could act, are kept ([`landing_facts.rs`](../mugen-characters/src/landing_facts.rs),
  [`landing_probe.rs`](src/rehearsal/landing_probe.rs)).
- **Finishing windows.** Last, each state of its own that one of its ways asks the opponent to
  be in (at most 12, `MOST_WINDOW_CANDIDATES`) gets a fight of its own under a fight's ordinary
  rules: the opponent, a copy of the character, is put in it as a hit would put it there, and
  nobody does anything. A state it never has control in and dies from is a window. Then each way
  naming it is pressed, and kept as a *finisher* when its state is entered, it changes how the
  window ends compared with the window left alone from the same place, and the opponent dies. A
  way that asks a distance and kills from the middle of its band is pressed again just inside the
  band's far edge, and where it doesn't kill there it is used only as near as it killed from
  ([`window_measurement.rs`](src/rehearsal/window_measurement.rs),
  [`finishing_windows.rs`](../mugen-characters/src/finishing_windows.rs)). At most 24 ways
  (`MOST_FINISHER_TRIALS`) and 24,576 player-ticks (`MOST_WINDOW_PLAYER_TICKS`) a character; a
  character none of whose ways names such a state pays nothing.

**Getting up.** A way out of a fall is read from the files only where they spell all of it out
([`recovery_route.rs`](../mugen-characters/src/recovery_route.rs)). Anything else that leads
out of a hit may be a costly escape, and is never guessed at.

**A shot nobody could measure.** A fired move whose reach the rehearsal couldn't measure is
taken to reach as far as the farthest shot of the same character that was measured, and beyond
that to land only now and then (one time in eight) until trying it says otherwise. How far the
character's punches, kicks or throws reach says nothing about it: a character with long limbs
and one unmeasured projectile doesn't fire it from across the screen on their account.

**What it can't learn this way.** Moves whose target state is worked out while the fight runs,
commands no buttons are found for, what a helper decides in its own states, a projectile whose
path changes in play, a mode entered by a move that hits, and anything past the allowances.
The catalog counts what it left out (`CatalogCoverage`). A character built around such moves
is played with fewer of them.

## During the fight: one decision, step by step

```mermaid
flowchart LR
    S[Sight of this tick] --> D[Delayed memory:<br/>read the enemy late]
    D --> T[Situation:<br/>where is it now,<br/>what is coming,<br/>is it open?]
    H[Habits and watched moves<br/>of this enemy] --> P
    T --> P[Planner:<br/>list options,<br/>score each against<br/>what the enemy may do]
    P --> E[Hands:<br/>press the buttons,<br/>check the move came out]
    E --> B[Buttons]
    E -. what it came to .-> L[Learning]
    L -.-> H
```

**1. It looks.** [`Situation`](src/situation.rs) takes the late sight and works out what it
means now: where someone seen walking has walked to by now, where someone seen jumping will
land, whether an attack seen starting is about to land (and whether it reaches), whether an
attack is over and has left its owner open (an attack made in the air is over when its player
lands), whether the opponent is stunned or lying down and for how long (after its own unguarded
hit, by what the files say that hit holds where every hit of the state holds alike and leaves the
opponent standing; otherwise by how long it was watched to stay so, and not a fixed number), whether it is held in a finishing window ([`SeenWindow`](src/seen_window.rs)),
and when the nearest projectile will meet its body. Most ticks weigh nothing and read little of that:
a tick that carries out what is under way, or holds what it kept while its player is hit, down
or held, only glances at each enemy ([`TickReading`](src/situation.rs)): where it is, whether its
player faces it, whether it stays up, its life and a finishing window. The whole situation is
read from the same sights, through the same code, only once something is weighed on the tick: a
decision, a cancel, a choice for getting up, an answer to a hit, the summing up of what an
action came to while its outcome is still watched. A projectile coming is answered before an opening is
taken: whoever fired is open, and what they fired is still on its way. The situation is also
filed in one of eight coarse kinds ([`TacticalContext`](src/tactical_context.rs)): is the
opponent near, did it start something in the last 45 ticks (guarding doesn't count), and is
the computer's own player being hit, guarding or getting up.

**2. It lists its options.** The [`Planner`](src/planner.rs) always has the seven plain
actions every character has: wait, guard standing (in the air, when it is up there), guard
crouching, walk in, and jump forward, back or straight up. A guard held in the air is counted
on to stop only what can be guarded in the air, as the fight has it. To those it adds a shortlist of the character's moves, 8 at level 1 up
to 32 at the top, of the ones it can make from where it stands, that reach within the ticks
its level looks ahead. A move none of whose ways can be made from there (more power than the
bar holds, a state it isn't in, a cancel it may not make) is passed over before its ways are
read, by what the catalog's columns of the ways say each move asks at the least
([`way_columns.rs`](../mugen-characters/src/way_columns.rs)), and of the tests a move is then
put to, the one that rules out most goes first. From level 4 it also weighs a jump in followed by an attack, and
entering or leaving one of its modes. At levels that cancel moves, its best attacks are weighed
again as *strings*. A move is on the list only by a way its verdict lets it press
([above](#before-the-fight-what-it-knows-of-a-character)); that is asked on every route to a
press, and again, for a press planned before its buttons go in (a string's follow-up, a motion
whose directions lead in), on the tick its last buttons go in, of the move they are pressed for:
the one hands that slip on a motion take its last frame for, and none when they press no button.
It asks of that tick alone: a command a longer `buffer.time` would keep true until control is
back is not waited for. Refused then, the button isn't pressed; and when being hit left no way of the move that could be made, the move is
counted as one that didn't come out, so that what it learns of the move counts the try.

**3. It weighs each option against what the opponent may do.** The opponent may begin one of
seven things ([`Commitment`](src/commitment.rs)): nothing, guard, a strike, a low attack, a
jump, a shot, or a throw. For each option against each of the seven, it works out what would
happen if the opponent began on any one of the next 24 ticks (`WINDOW` in
[`exchange.rs`](src/exchange.rs)), or on any of the ticks since it last saw him that he could
have begun something on unseen ([below](#attacks-it-cant-see-yet)), each as likely: whose boxes
land first, who is out of reach, who is still stuck in a move that missed. For a plain
action, which takes its player one way only, each of those tests is a run of ticks, so the
window is counted as sets of ticks held in one 32-bit word, and each start it didn't see in
closed form ([`planner/plain_ticks.rs`](src/planner/plain_ticks.rs)). The
opponent's side of that is played by real moves of its character, the ones this opponent is
expected to use ([below](#what-it-learns-while-playing)), worked out from tables of its catalog
made once with its character's brief ([`expected_moves.rs`](src/expected_moves.rs)). Each outcome becomes points
(constants in [`planner.rs`](src/planner.rs)):

| Part of an outcome | Points |
|---|---|
| Each thousandth of the opponent's life bar taken (`DEALT_WEIGHT`) | +8 |
| Each thousandth of its own life bar lost (`TAKEN_WEIGHT`) | −10 |
| Each tick left open (`OPEN_TICK_WEIGHT`) | −2 |
| Power spent (`POWER_PER_POINT`) | −1 for every 50 |
| Where it leaves the player standing (`MOST_SPACE_VALUE`) | up to ±32 |
| What isn't known of the move (`PARTLY_UNKNOWN`, `WHOLLY_UNKNOWN`) | −16 or −32 |

So a hit that takes a tenth of the opponent's bar is worth 800 points before anything else.
The seven outcomes of an option are then averaged, each weighed by how likely that
commitment is in this situation. Before it has seen anything of this opponent, those chances
come from a table of what fighting games are generally like (`KNOWN_BEFOREHAND` in
[`tactical_context.rs`](src/tactical_context.rs)): far away people jump and fire, up close they
strike, go low and throw. As it watches, the table moves toward what this opponent really does.

What is clearly seen settles it. Against an attack on its way, the options are weighed
against that attack alone. Against an opponent seen open, whatever it may do is taken to
start only once it can act again, so an attack that lands in the opening risks nothing.
Two more things weigh in. When it isn't ahead and the round would run out of time at the
pace it is going, waiting and guarding are charged for the time they let go by. And what it
has learned of how far off its scores were against this opponent corrects them.

**4. It picks.** It picks the best option as often as its level says: 50 times in 100 at level
1, 97 at level 8. Otherwise it picks one of the next four (weighed 8, 4, 2, 1:
`RUNNER_UP_WEIGHTS`), only among those not too much worse than the best (`most_score_loss` in
the level table). When nothing is coming, one such pick in four (`UNTRIED_ONE_IN`) goes to a
move it has never tried: trying is how it finds out what a move does.

Before the pick, some options are left out by the rules in
[Tactics and rules](#tactics-it-has-and-rules-it-keeps): attacks that are resting, and, at
levels below 8, attacks or guards that don't occur to it at that moment.

**5. Its hands carry it out.** [`Execution`](src/execution.rs) enters the move as a person
does: gets into the stance it is made from, lets go of what was held if the next press needs
it, presses the buttons frame by frame, then looks for a few ticks whether the character went
into the move's state (`LOOK_FOR_STATE_TICKS`). Nothing sets a state or a command. If the
move didn't come out, it learns that those buttons don't work from there. A plain action
(walking, waiting, guarding) is held until the next decision: 28 ticks at level 1, 5 at level 8.

A move entered with more than one frame of buttons is a motion, and its hands get a motion
right only so often: 5 times in 100 at level 1, 99 at level 8. When they slip, the
directions are lost: only the motion's last frame goes in, by itself, on the tick the motion
would have ended. What that press makes is read from the character's command file, in the
order the file reads its entries: often the plain attack of the button, but a button pressed
with forward may make another move the file reads first, and the slip is taken for that one.
A last frame that holds down makes the player crouch first: the hands hold down all through
the motion and press once it crouches, and the slip is the crouching attack of that button.
If the character isn't crouching by the time crouching was measured to take, the button is
never pressed: it was weighed crouching, and standing it could make something else.
Where the press would make nothing it can weigh, or an attack that is resting, the button is
left out and only the directions are held, which is a walk, a jump, or standing still. So is
it where holding down through the motion, pressing and letting go would finish the command
of a resting move, as a move on letting go of down held long would be. And where holding down
through the motion could itself put the character in a resting attack, as one a character
enters by crouching with down held and nothing pressed (even one that asks to have been
crouching a while, if the hold lasts that long), the hands hold nothing at all and wait
through the motion. That is judged from wherever the character is when the hold begins, and
whatever the hold can't tell about such an entry (control, contact, what isn't read of it) is
taken as met: when in doubt, nothing is held. The
planner knows its hands, and weighs a motion as worth what it comes to when it works plus
what the slip comes to when it doesn't ([`planner/slips.rs`](src/planner/slips.rs)): a slip into
a plain action or a move of the shortlist takes it as the decision weighed it.

### A worked example: you sweep every time your guard holds

Say the computer plays Kung Fu Man at level 4, the level the stock game ships with
(`Difficulty = 4` in `mugen.cfg`). You block its standing punch and sweep it at once, again
and again.

- **It can't react to the sweep.** At level 4 it sees you 24 ticks late. A quick low attack
  lands sooner than that: by the time it sees the sweep start, the sweep has already landed.
  The only answer is to expect it.
- **It watches the sweep.** Each time, it follows the move you made
  ([`move_watch.rs`](src/move_watch.rs)): how long until its hit boxes came out, how far they
  reached, what it took off its bar, and that it hit it crouching or standing. After 3
  sightings that agree (level 4's `watched_sightings_needed`), the watched timing, reach and
  damage stand for your sweep in place of what your character's files say
  ([`move_reading.rs`](src/move_reading.rs)), but for how long it lasts where the files tell
  it and nothing in the fight can change it: what was watched is longer and less sure, and would
  show a recovery that is over as still open. How the sweep must be guarded stays what the
  files say unless the computer has seen a guard stop it: not having seen something never
  overrides what is known.
- **It counts where you sweep.** Each sweep is counted as a low attack begun in the situation
  of the tick it began: near, nothing started by you in the last 45 ticks (your guard doesn't
  count), and the computer not on the back foot. In that situation the table known beforehand
  gives a low attack 12 chances in 100. Every sweep counted there pushes that share up
  ([`opponent_habits.rs`](src/opponent_habits.rs)), and every 24 ticks you stand free doing
  nothing pushes "nothing" up.
- **Its scores change.** With a low attack now likely when you are near, the options a low
  attack beats are worth less there (a standing guard, and any attack slower than your sweep)
  and a crouching guard is worth more. And each time the punch you blocked ends with the
  computer on the floor, that punch is expected to come to less: a quarter of the way per
  outcome (`MOVE_CORRECTION_DIVISOR`), so after a few rounds of this it reaches for other moves.
- **What it can't do about it.** While its own punch is recovering, it can't guard at all, so
  no guard stops a sweep that lands there. And it doesn't yet count what you do *while it is
  stuck in its own move* apart from what you do when both of you are free: it learns "this
  person goes low a lot" and "this punch keeps losing", not "this person sweeps whatever I
  leave open". So this pattern is answered slowly, one of its moves at a time
  ([What it doesn't do yet](#what-it-doesnt-do-yet)).
- **It is still a level-4 player.** It only guards in the moments when defending occurs to it,
  about one spell in five at level 4 (`defence_percent` 20), and it picks its best idea 78
  times in 100. At level 8 it always thinks of defending, sees you 15 ticks late, and decides
  again every 5 ticks.
- **If you change, it follows.** Each new count fades the older ones there by one part in 32
  (`FADES_ONE_PART_IN`), so if you stop sweeping and start throwing, the shares move toward
  throws as soon as you throw in that situation.

## Jumping in, attacks it can't see yet, and landing

### Jump-ins

From level 4 it weighs jumping at you and attacking on the way down. Whether that attack
reaches is read from what its rehearsal measured of the move
([`planner/measured_jump_ins.rs`](src/planner/measured_jump_ins.rs)): the boxes the move had
on each tick it could hit, laid from where the computer stands now, facing you, against your
body as the screen shows it. The move is taken to reach when those boxes overlap your body on
two ticks or more, or on one with a little to spare. You are taken to stay where it sees you
for the whole jump: an approximation, named as one. If you are lying down, only a move that
hits someone lying meets you until you are up, and from then on the body your character
stands ready in. Where nothing was measured that fits (the move wasn't rehearsed, the jump
would leave the ground in a way none rehearsed did, or you are in the air), it falls back on
working the reach out from its jump's arc. Its hands press the move where they always do; the
rehearsal's other press ticks are kept, and not used yet.

### Attacks it can't see yet

It sees you late, so by the time it decides you may already have begun something it hasn't
seen ([`unseen.rs`](src/unseen.rs)). Each of the seven things you may begin is still counted
as one start, but that start may now lie on any tick since you could last have begun
something unseen, as well as on any of the next 24: since the newest sight it has of you,
when that sight showed you free, or since the moment that sight lets it work out you were
free again. All those places are as likely as each other, so the total weight stays the same
and some of it moves into the past. A start in the past is at its own point of its timeline
now: still starting, it lands when it would; already active, it meets the computer on the
first tick left on which the computer is where it reaches and can be hit by it there; over, it
touches nothing more and leaves you recovering. Where it saw you moving and that movement is
carried past the earliest such tick, nothing is placed in the past: the place you are taken
to be in is no place a start made then would have left you.

What this changes: just after it gets up, or just after you were free a moment ago, a guard
is worth more against a quick attack you may already have started, and walking or attacking
into it worth less. The later a level sees you, the more ticks lie in the past.

### Landing

A jump ends on the ground, and the computer can't guard crouching or act for a few ticks
after it touches down. When it weighs a plain jump, or a jump-in with its air move, it now
prices that landing at the take-off ([`planner/landing_exposure.rs`](src/planner/landing_exposure.rs)):

- Of your low attacks and throws, the starts whose active ticks meet those ticks after
  touchdown, and that reach where the jump comes down, are counted, beyond the 24 ticks too.
  The chance one of them meets the landing, times what such a hit takes, is the price.
- A jump-in whose attack touches holds you, so it is charged only as often as that attack
  misses: as its own attempts against you showed, or, before there are any, as its reach
  promises, but never more than even odds.
- What the rest of the scoring already counted of those very starts is left out, so the
  landing is charged once.
- The price starts from half of that chance (`PRIOR_SHARE_NUMERATOR` and
  `PRIOR_SHARE_DENOMINATOR`). Half was chosen from development runs: the whole chance made it
  give up jumps that paid against people who don't punish landings, and a quarter or none
  made the hardest level worse.

It also learns how often you actually meet its landings ([`landing_rates.rs`](src/landing_rates.rs)).
Each take-off whose landing some start of yours could meet is followed with its own body: hit
on those ticks after touchdown, or not. They are counted in four boxes: a plain jump or a
jump-in, by whether you were free or reeling, stunned by a guard or down when it decided. The
counts are blended with the starting price as if that price were 4 landings already seen
(`PRIOR_STRENGTH`): with `n` landings counted and `k` of them hit, the price is
`(4 · ½ · p + k) / (4 + n)`, where `p` is the chance worked out above. Older counts fade by a
twelfth at each new landing of the same box. A take-off is followed through a long jump start
too: a decision made while its player is still crouching to jump doesn't drop it, and one that
never leaves the ground is counted as never left. The counts are kept per enemy and start
afresh in each fight. A player with learning switched off for measurement follows no landing
and prices every take-off at the starting price.

## Finishing moves

Some games hold a beaten fighter in a state of their own, where the winner may enter a
finishing move with a command. The computer sees such a window as a person does
([`SeenWindow`](src/seen_window.rs)): the opponent's own body, as late as its level sees, in a
state its own character's rehearsal measured to be a window, attacking with nothing and with
nothing of it out, for at least two ticks (`WINDOW_SEEN_TICKS`), and no other enemy alive. A
helper standing in for the opponent is never seen in one.

A finisher is then the same candidate as any move ([`planner/finishers.rs`](src/planner/finishers.rs)):
the same shortlist, the same verdict, the same weighing and the same hands, which can fumble its
motion. Only its numbers are measured ones: it is priced only from where the rehearsal saw it
work, its state is entered as many ticks after its first button as it was there, and it takes
the opponent's whole bar. One that can't be entered before the window ends, paid for or pressed
from where its player stands isn't set about; with none in reach, it walks to where the nearest
was pressed from. Nothing is added on top to tune, and what it learns of its moves and its kinds
of action takes nothing from a finisher. Windows seen, finishers attempted, entered and fumbled,
and windows that ran out are counted ([`finishing_episodes.rs`](src/finishing_episodes.rs)).

Only one kind is supported: a window in the game's own states, and a command that names it. A
finisher no command enters, one that needs a helper, a window told only by a variable, one the
rehearsal can't reach (a later round, set-up it doesn't give) and one in the winner's own states
are not.

## Not starting the same attack a third time

The rule against repeating one attack ([below](#tactics-it-has-and-rules-it-keeps)) leaves out
buttons it can tell would make an attack that rests. Some characters remember a press of
their own: a press leaves a marker, an object of the character's own, and its states start an
attack when they find that marker later, while it is still out. A press made for one move can
then start a resting attack a moment later. The computer is told which of its own markers are
out and how long its own hit pause lasts, and before it sets about a move, a string's
follow-up or a change of mode it reads what each of its presses would leave
([`planner/press_markers.rs`](src/planner/press_markers.rs)): if a resting move's way in reads
such a marker on a tick that way in can be passed, from where the computer is (still in the
move under way, free once it is over, or in the move the presses are for), the presses are
refused. Where that depends on something it can't tell (when the move under way ends, a
contact that may or may not come, another marker that isn't out, a landing), they aren't.

The same goes for a double motion's tail: buttons that make a resting move's command true by
themselves on a later tick than the first, where the character's order of entries no longer
picks the move that was meant, are refused too.

## What it learns while playing

A computer player learns two kinds of thing: about the person, and about its own character.
What it learns of an enemy is kept in a record for that enemy
([`EnemyRecord`](src/enemy_record.rs)), so in a team fight turning to the other enemy and
back forgets nothing. Learning about the opponent can be switched off for measurement
([`Policy`](src/computer_player.rs)); the game plays with it on.

| What it learns | What changes in its play | How fast |
|---|---|---|
| **Your habits by situation** ([`OpponentHabits`](src/opponent_habits.rs)): how often you begin each of the seven things in each of the eight situations, and how often you do nothing. | The chances every option is weighed by. Someone who never fires stops being guarded against shots; someone who always goes low gets crouching guards. | The table known beforehand counts as one window watched (`KNOWN_BEFOREHAND_WINDOWS`), so a few sightings move it a lot. A quiet situation borrows from how you play elsewhere (`POOLED_WINDOWS` 2). Older counts fade by one part in 32 per new one. How much it all weighs is the level's `learned_influence_percent`: 10 in 100 at level 1, all of it at level 8. |
| **Your moves as it watches them** ([`WatchedMoves`](src/watched_moves.rs)): for each move, its start-up, reach, how long it lasted, what it took on a hit and on a guard, how it met the computer's body; for shots, where they came out, their speed and how long they lasted. | The threat of an attack it sees and the opening after it are read from what your moves really did, not from your files. How a move must be guarded stays what the files say, unless a guard was seen stopping it; only for a move the files say nothing of is it read from what was watched alone. | A move is known as an attack from its first sighting. Its numbers take over after 4 agreeing sightings at levels 1 and 2, 3 at levels 3 and 4, 2 from level 5. Up to 16 variants are kept (`MOVES_WATCHED`), up to 3 per move (`MOST_VARIANTS`). |
| **Which of your moves you use** ([`ExpectedMoves`](src/expected_moves.rs), from the last 32 things you began: `COMMITMENTS_KEPT`). | When it weighs "you may strike now", the strike stands for the moves you actually use, not your character's fastest or heaviest. Moves you never showed keep a share, which shrinks as you keep using the same few. Your power bar is read: a move the bar showed too little power for counts a quarter as much (`BEYOND_THE_BAR_PARTS`), since the bar may have filled since. | Each new thing you begin. |
| **How far off its scores were** ([`ActionValues`](src/experience.rs)): for each kind of action in each situation, the running average of what it came to minus what was expected. | Scores are corrected by it. | Each outcome moves the average an eighth of the way (`LEARNING_DIVISOR`). A correction is used only after 3 outcomes (`LEAST_OUTCOMES`) and only as far as it has made past predictions better: one that only follows luck is left out. |
| **What its own moves do in this fight** ([`MoveExperiences`](src/experience.rs)), whoever it faces. | A move that keeps being beaten or missing is expected to come to less. | A quarter of the way per outcome (`MOVE_CORRECTION_DIVISOR`). It remembers up to 64 of its moves at once (`MOVES_REMEMBERED`), each kept as the move it is, so no two moves mix up what they taught it. A character with more moves keeps them all until 64 are known; after that, a move pressed for the first time takes the place of the move it pressed least in the fight, which is forgotten whole, and what that move was still waiting to learn is dropped. |
| **Whether its own presses come out and touch** ([`MoveExperiences`](src/experience.rs), [`ContactRecord`](src/contact.rs), [`OwnAttempts`](src/own_attempts.rs)). | Buttons that don't lead to the move from where they were pressed are trusted less (never under an eighth); a move that touches less often than its reach promised is weighed less likely to touch, against this enemy. | A quarter of the way per press or attempt. A move at the lowest is given another chance every 20 seconds (`RETRY_AFTER_TICKS` 1,200). |
| **How often you meet its landings** ([`LandingRates`](src/landing_rates.rs)), from level 2. | What a take-off is priced at ([Landing](#landing)). | Each take-off whose landing could be met; older counts fade by a twelfth at each new one of the same kind. |
| **What getting up costs it** ([`FallCosts`](src/fall_costs.rs)). | It presses to recover from fewer falls if recovering keeps getting it hit again. | Life lost in the 3 seconds after each fall (`COST_TICKS` 180), compared over at least 3 falls of each choice (`ENOUGH_FALLS`). |

**From one fight to the next, only your habits carry.** In modes where fights follow each other
(the next opponent of an arcade or team run, the same match after a continue, the next match
from the same select screen) what was learned of a character a person plays is handed to the
next computer player that meets that character
([`habits_of_people.rs`](src/habits_of_people.rs)). It is kept by character, so
choosing another character starts afresh, and going back to the title forgets everything. If
two people on one side play the same character, nothing is carried for it: two people are never
made into one. Everything else (watched moves, score corrections, what its own moves did)
stays in its fight. Nothing it learns is kept from one run of the game to the next.

## Tactics it has and rules it keeps

**No match carried by one move** ([`RecentStarts`](src/recent_starts.rs), `RestRule::FAIR`). A
planner picks what scores best, and what scored best a moment ago scores best again. Left
alone, it would throw one projectile over and over. So an attack started twice within five
seconds (300 ticks) *rests*: it can't be chosen until the first of those starts is five seconds
old. Shots also rest as a group after three starts of anything fired, so alternating two
projectiles is no way round. The rule is the same at every level. You will see it vary its
attacks; nothing limits what you repeat.

*What counts as a start.* An attack counts when its state is seen entered, whatever buttons led
there, and only then: a cancel pressed while its player is still in the state that cancel leads
to counts once that state is entered again, not before. A move is taken to have come out when its
player is seen in its state, or already in a state it came to from it since the buttons went in,
as after a throw that touches at once; not while its player is still in the state it was in as
they went in, which a hit's pause can show as just entered after the move before: such buttons,
pressed into the pause, come out once it is over, and that is when they count. A move whose
buttons once came out as another attack rests with it ([`other_outcomes.rs`](src/other_outcomes.rs)).

*What it declines beforehand.* The rule decides what may be chosen, but buttons can come out as
something else than what they were pressed for, so the computer also leaves out buttons it can
tell would come out as a resting attack:

- a move on the very buttons of a resting one;
- a press that would finish a resting motion with directions its hands just held;
- a move, a string's follow-up, a slip's press or a change of mode whose buttons, laid after the
  last ten changes of what its hands held ([`held_changes.rs`](src/held_changes.rs)), would make
  a resting move's command true, read by the character's own command matcher: buttons pressed
  together, how long one was held before it was let go, `>`, held directions, `time` and how
  long a command stays true. So three presses of one button meant for three moves don't finish a
  fourth that presses it three times. What was held is read as the fight read it: a player
  turned around reads what it held the other way round, and the turn itself presses and lets go
  of nothing: what is held stays held, on its new side. Where the command would read further back than those ten changes,
  the move is left out too, as nobody can tell;
- a cancel whose last press would land after the move it follows is over;
- a motion whose last press alone starts a resting attack while its player may be turned around
  before that press: it faces away from its opponent (a player free on its feet is turned to face
  it on its next tick, before the buttons are read), or an opponent in the air may come over it,
  going on from where it was seen as fast as it was seen moving, for as long ago as it was seen
  and until the press, with a little to spare;
- a motion that presses a button before its last press, such as a button pressed three times,
  while what that button makes alone where it goes in rests: that the motion came out before
  speaks only of its last press; and such a motion pressed as a cancel from the very state it
  leads to, unless the rule has room for two more starts of it, as laid after the same button
  pressed just before its presses may finish its command twice;
- until it has come out as things are, one press of two buttons together, or of a button with a
  direction held, while the plain attack of any of its buttons rests where the press goes in: as
  a cancel, what one of those buttons alone has a way to make from the state its player is in;
  otherwise, from the stance it is pressed in, unless the catalog reads the press to make that
  move and nothing else;
- a string's follow-up that needs the move before it to touch, when its buttons after a miss
  would make an attack that rests by then, counting the string's own moves before it: so a missed
  light punch followed by a super on the same button doesn't make the light punch a third time;
- a press whose own way may not take it (its verdict is a try), when what the same buttons fall
  through to in the character's order of entries is a resting attack. The catalog keeps, for each
  press, up to four moves below its own that the same buttons meet
  ([`press_entries.rs`](../mugen-characters/src/press_entries.rs)), and they are read from the
  stance the player is in as the buttons go in: so a special pressed while its own shot is still
  out, which its way forbids, doesn't come out as a resting punch. What its own sight shows of a
  way, a helper or a shot of its own out, is read rather than tried.

Dashes, hops back and mode changes never rest.

*What it can't foresee.* These checks read the character's command files and what was seen. They
don't cover:

- characters that read buttons through input systems of their own, such as helpers that
  remember a press and start an attack with it later, while the button is still held or after
  the computer has chosen something else. Markers its own character leaves for a press are read
  ([Not starting the same attack a third time](#not-starting-the-same-attack-a-third-time)),
  but only for the presses of a move, a follow-up or a mode change, not for what a held guard
  presses;
- a plain attack that chains from itself by a way that needs neither control nor a state, which
  reads as a fresh start rather than a cancel;
- an air move's follow-up that its cancel lets begin anywhere, once its player has landed before
  it: it is taken to be made where the cancel allows it, which is on the ground too;
- a turn from a teleport, or from a body carried by its own move: where an opponent will be is a
  guess from where it was seen and how fast it was moving.

*What was measured.* On a fixed set of runs (each development character against the eighteen
scripted opponents with one seed, at levels 4, 5 and 8; and the stock character against a
scripted opponent that baits and sweeps, 2,783 seeds both ways at level 8 and 939 at level 5),
counting starts over the rule both by what was seen on the screen and by the computer's own count:

| Runs | Level | Matches | Starts over the rule | Matches with one |
|---|---|---|---|---|
| Development characters | 4 | 864 | none seen | none |
| | 5 | 864 | 4 | 4 |
| | 8 | 864 | 12 | 11 |
| Stock character, baiting opponent | 8 | 5,566 | none seen | none |
| | 5 | 1,878 | none seen | none |

They are on four of the twelve development characters. Each was traced to one of the kinds
above but one, which looks like a self-chaining plain attack and wasn't confirmed, and no match
had the same attack go over the rule twice in one five-second window. That is what was
seen, not a promise: another character or another way of playing may find more.

**No shots that can't reach** ([`planner/shot_paths.rs`](src/planner/shot_paths.rs)). The
rehearsal followed where each of its projectiles flies. Before firing, it lays that path
from where it stands against where you may be over the ticks the shot travels: on the jump
you are on, lying down, or standing. A shot whose whole path misses you everywhere isn't an
option. A ground shot against someone high on a jump stays in its pocket.

**A bounded allowance for caution** ([`CautionAllowance`](src/caution.rs)). Waiting, guarding,
jumping back or up and backdashing when nothing threatens is fair play, but nobody does it
forever. Of the last 600 ticks (`CAUTION_WINDOW_TICKS`, 10 seconds), at most 120
(`CAUTION_ALLOWANCE_TICKS`, 2 seconds) may go on such caution while it is thinking of attacking.
Past that, those options are dropped until the window frees some, unless nothing engaging is
left to do. Defending against something seen coming is never limited.

**Coming in through shots** ([`ApproachPlan`](src/approach_plan.rs)). Against someone who
fires from across the screen, one decision at a time says waiting out of reach is safer than
one step in, and the computer never gets closer. So once an enemy has fired twice within 240
ticks (`PRESSURE_COUNT`, `PRESSURE_SPAN_TICKS`) while the computer stands free out of reach, it
takes up a purpose that lasts across decisions: walk in; when a shot is seen that would land
before the next decision, guard it the way it must be guarded; walk again. Once in reach,
ordinary decisions take over. Being hit by something else, being knocked down, the enemy
stopping or coming in, or 600 ticks (`MOST_HELD_TICKS`) end it.

**Falls and getting up** ([`FallRecovery`](src/fall_recovery.rs)). While it is hit or knocked
down it decides only what to do once it can act, priced once for the tick it can act again and
weighed again only when something that could change it happens. It can act when it has control,
or when it rests in a mode its states tell that its rehearsal saw moves come out of: some
characters fly in states that never give control, and a hit there returns to the flight. A
stun of its own that no move came out of is waited out. Where its character's files give a way to
recover, it presses it as a reflex, in as many falls of 100 as its level says, a few ticks
into the fall (drawn each fall), and never before it could have taken in that it was hit.
Near the floor it times one press for the last tick before landing. Whether it comes back
with something already chosen is the level's `wake_up_percent`; otherwise it decides once
it is up, at its usual pace.

**Strings** ([`planner/strings.rs`](src/planner/strings.rs)). Whether a move hit is known too
late to choose what follows it, so someone who knows a character presses the next move
without waiting. From level 5 the computer does the same: it plans 1, 2 or 3 follow-ups with
the first move, each pressed once, on the tick after the move before can first touch. It
weighs a string as what it is: after a hit the rest lands, after a guard the rest is guarded
and leaves it open longer, after a miss the rest may come out into the air. A follow-up made
in the air isn't pressed once its player has landed, or will have before its buttons are all
in, and one whose player lands on the way to its buttons is given up before the next: they
would make what they make on the ground.

**Modes** ([`planner/mode_plans.rs`](src/planner/mode_plans.rs)). From level 4, entering or
leaving a mode is an option, worth what can be done from where it leaves the player. In a
flight, moves are set about by steering with held directions to where they reach.

**Team fights.** It sees up to two enemies (`ENEMIES_SEEN`) on every tick, each under a name it
can only compare ([`EnemyIdentity`](src/enemy_identity.rs)), with a record each. An action
belongs to the enemy it was chosen against: a plan under way goes on toward that body even if
the fight turns the computer to the other one, and what it took off that enemy is credited to
that action. The next member of a team that fights in turns is a new enemy with an empty record.

**Hesitation at lower levels** ([`Willingness`](src/willingness.rs)). A newcomer hesitates
between attacks and often forgets to block. So a level below 8, for a third of a second at a
time (`SPELL_TICKS` 20), does or doesn't think of attacking, and does or doesn't think of
defending, as often as its level says. While it doesn't, those options aren't on its list.
It never picks a worse attack because of it: it is about whether, not which. A move that
follows one that already touched is never held back.

## The eight levels

Every number below is a row of the table `LEVELS` in [`difficulty.rs`](src/difficulty.rs).
A game sets its level with `Difficulty` under `[Options]` in `mugen.cfg`; without one it is 4.

| | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|
| Sees its opponent late by, ticks (`observation_delay`) | 30 | 28 | 26 | 24 | 22 | 20 | 18 | 15 |
| Takes in what happened to its own body late by, ticks (`own_event_delay`) | 30 | 28 | 26 | 24 | 22 | 20 | 18 | 15 |
| Holds a plain action before deciding again, ticks (`decision_interval`) | 28 | 24 | 21 | 16 | 15 | 12 | 8 | 5 |
| Moves weighed per decision (`shortlist`) | 8 | 8 | 12 | 16 | 18 | 24 | 32 | 32 |
| Looks ahead, ticks (`horizon`) | 12 | 15 | 17 | 21 | 24 | 29 | 32 | 48 |
| Plans a jump in or a mode change first (`plan_steps` 2) | no | no | no | yes | yes | yes | yes | yes |
| Picks its best option, in 100 (`best_choice_percent`) | 50 | 60 | 67 | 78 | 83 | 90 | 94 | 97 |
| How much worse a second choice may score, points (`most_score_loss`) | 512 | 384 | 256 | 192 | 112 | 80 | 48 | 24 |
| Gets a motion right, in 100 (`recipe_success_percent`) | 5 | 10 | 15 | 50 | 55 | 55 | 98 | 99 |
| Thinks of attacking, spells in 100 (`attack_percent`) | 25 | 45 | 52 | 60 | 64 | 70 | 85 | 100 |
| Thinks of defending, spells in 100 (`defence_percent`) | 8 | 12 | 15 | 20 | 25 | 40 | 70 | 100 |
| How much what it learned weighs, in 100 (`learned_influence_percent`) | 10 | 15 | 25 | 35 | 45 | 65 | 80 | 100 |
| Cancels it presses after a move (`cancels`) | 0 | 0 | 0 | 0 | 1 | 2 | 3 | 3 |
| Presses to recover from a fall, in 100 falls (`recovery_percent`) | 15 | 25 | 35 | 50 | 65 | 80 | 92 | 98 |
| Starts pressing that many ticks into a fall, at the soonest (`recovery_delay`) | 9 | 8 | 7 | 6 | 5 | 4 | 3 | 3 |
| Comes back from a hit with something chosen, in 100 (`wake_up_percent`) | 45 | 58 | 68 | 80 | 84 | 100 | 100 | 100 |
| Agreeing sightings before a watched move replaces the files (`watched_sightings_needed`) | 4 | 4 | 3 | 3 | 2 | 2 | 2 | 2 |
| Prices its landings and learns how often they are met (`weighs_landings`) | no | yes | yes | yes | yes | yes | yes | yes |

What they feel like:

- **Level 1** sees you half a second late and decides about twice a second. Its hands almost
  never get a motion right, so special moves rarely come out. It thinks of attacking a
  quarter of the time and of blocking less than one time in ten, cancels nothing, and mostly
  stays down when knocked down. It doesn't price its landings or learn how often they are
  met: doing so made it harder to beat. It is meant to be beatable by someone new.
- **Level 4** sees you 0.4 seconds late and decides about four times a second.
  It attacks a little over half the time, blocks in about a fifth of its spells, gets every
  other motion right, plans jump-ins and recovers from half its falls.
- **Level 8** sees you a quarter of a second late and decides every 5 ticks. It always thinks
  of attacking and defending, nearly always picks its best option, almost never fumbles a
  motion, cancels up to three moves, uses all it has learned and nearly always recovers.

Two kinds of number make a level. How often it decides and how far it looks ahead decide
which level beats which, computer against computer. What a person feels is mostly the hands
and the willingness: how often a motion comes out and how often it attacks or defends. Every
row only ever stays the same or gets better from one level to the next, and a test holds the
table to that.

## What it doesn't do yet

- **It doesn't search the future.** The planner is a model: it scores options against what
  the opponent may begin in the next 24 ticks. It doesn't play the fight forward, and it
  doesn't find combos that the catalog doesn't describe.
- **It learns how often, not in what order.** Someone who alternates two things is taken to do
  each half the time; when you will do the next thing isn't learned.
- **It reacts as late as its level.** Anything that lands sooner than its delay can only be
  expected from habits, never seen in time.
- **It learns little of who punishes what.** What an opponent begins while the computer is
  stuck in its own move (the recovery of a guarded or missed attack) is counted with everything
  else that opponent does, and what a guarded move risks is worked out from those general
  habits. Only its landings are learned apart ([Landing](#landing)). Someone who blocks and then
  punishes the same recovery is answered only as each of its moves is seen to lose, move by
  move.
- **A guard chosen on a guess is held only until the next decision.** It isn't kept up for as
  long as the guess was about.
- **Some chances are set by hand.** What happens between a body on the ground and one in the
  air, or how often an idle opponent is hit, are fixed numbers in
  [`planner.rs`](src/planner.rs), not measured per character.
- **It plays with what the files and rehearsal show.** A character whose moves can't be read
  or found by pressing is played with fewer moves; a mode is found only when a move that hits
  nothing enters it and something measurable changes.
- **Strings are pressed once.** A follow-up is pressed on one planned tick, not mashed, and the
  computer doesn't check that the move before touched.
- **Not every press is read against the commands of what rests.** That check reads the commands
  of the character's files only: a move found by pressing buttons, whose motion its files keep
  elsewhere, isn't read, nor are a move's conditions that a command be false. A resting move is
  read for buttons pressed where it can be made: in its own stance, or in the air or on the
  ground where a way of it from no particular state lets a player there make it, as a special
  made standing or in the air alike; a move made only from particular states, a cancel, is read
  in its stance only. It takes its player to face the same way while the buttons go in, and
  lays a move's buttons at the soonest its hands could press them, a jump or a steer as its
  first tick. Walking, guarding, jumping and letting go aren't read against it: none of them
  presses a button, so none finishes a command that ends in pressing one, but a command that
  ends in letting go, or in directions, can still come out of them. Nor are the buttons that
  get it out of a fall. A command the hands already finished before the decision, and that is
  still true, holds back every move until it is over, and may still come out by itself. And,
  but for a string's follow-up after a miss, the check asks only whether a press would start an
  attack that already rests, not what the candidate's own presses start first: a multi-press
  motion set about from another state than its own, or as a plain decision, can still, rarely,
  start its move twice by its own presses when the move has been started once: its first press
  finishes the command with buttons pressed just before, and its remaining presses finish it
  again. As a cancel from its own state, it is set about only while the rule has room for both
  starts. A press a motion makes before its last is judged by the moves of one press the
  catalog has: from the stance the motion is made in, then from the state the press before it
  makes, where one of those moves has a way from it; a press the catalog makes nothing of there
  is taken to make nothing. A press is judged by the stance of the move it is pressed for, not
  by the state its player is in when it goes in: what the same button makes from a particular
  state off the ground, such as a flight, or from the air for a move made on the ground, isn't
  read.
- **Behind on the clock, it doesn't plan a comeback.** The timer only charges standing still;
  what to do with the time left when losing isn't planned.

### Known limits of this version

- **The levels haven't been set again as a whole** for what jumping in, the unseen start, the
  landing price, honest fumbles and choosing under a rhythm of hits changed. Only how often
  levels 4 and 5 get a motion right was reset. Level 1 wins less against plain scripted play
  than it did: some of its wins came from accidents that are gone. Hit in a steady rhythm, every
  level now chooses again, but what it chooses doesn't yet answer the rhythm.
- **Movements you repeat aren't answered yet.** Someone who does the same thing again and
  again is answered only through the general habits above. On the stock character a repeated
  sweep wins every match against levels 1 to 7, and an air kick then a sweep beats levels 1 to 3
  every time. Four ways of answering it were built, measured on play they weren't tuned on, and
  refused; answering them is still open.
- **A press can still come out as a resting attack** where its player's stance changes between
  the choice and the press: a super's buttons pressed as a cancel while landing can be caught by
  a ground attack once control returns.
- **Fair play can still break on some characters.** On characters whose own input markers can
  be completed by what a guard's hold presses, an attack can still be started a third time:
  holding a guard is not checked against the markers.
- **Kept out at levels 4 and 5.** With motions coming out more often, those levels dash and
  dash back far more and throw more specials that miss and are punished: they lose more to
  someone who keeps them at a distance than they did. On some characters level 5 also loses
  more to low attacks than before.
- **Being hit first is charged to the move.** When a move it set about is cut short by a hit,
  what it learns of that move takes the whole loss, which makes the middle levels attack
  less after being beaten to it a few times.
- **Waiting while you are mid jump attack.** Seeing you late, it can take you for no threat
  while your jump attack is already on its way, and price waiting as safe.

## Measuring it

The computer is tuned and judged with the example `computer_strength`, run on a game folder:

```sh
cargo run --release -p mugen-ai --example computer_strength -- /path/to/game --mode loops --set train
```

Its options are listed at the top of [`computer_strength.rs`](examples/computer_strength.rs).
Those that judge it as a person meets it:

| Mode or option | What it does |
|---|---|
| `--mode tactics` (the default), `ladder`, `teams` | Against scripted opponents, each level against the next, two against two. |
| `--mode loops` | Against the loops a person repeats, made from the opponent's own moves: one move again and again, two in turn, two with a wait or a walk, those a person tries next, and loops that switch once one is answered. The worst loop of each level is reported, not the mean. |
| `--mode loop-study` | Every decision against a loop: what the computer was doing when each hit landed, how far its reading of the opponent was from the truth, what hit it as it got up. |
| `--mode people` | Against stand-ins for a newcomer and a medium player, and whether each level beats the one below against each. |
| `--set train`, `held-out`, `all` | A fixed split of seeds and loops. Nothing is ever tuned on `held-out`. |
| `--character @3`, given twice; `--one-way` | Characters by their place on the game's roster, so none is named in an output; two of them make a matchup, played one way round with `--one-way`. |
| `--pairs file`, `--mode compare` | One line a seed played from both sides, and two such files compared pair by pair with one-sided 95% bounds. |
| `--mode trace`, `--mode audit` | One match's decisions, and what the planner expected against what copies of the fight came to. |

The example [`computer_profile`](examples/computer_profile.rs) plays the scripted fight with the
computer on both sides at level 8 and does each tick's work of its players again on copies,
with memory walked before each so that it starts cold: a loop for a profiler, such as callgrind
with a phone-sized cache.
`measured_windows` prints what a game's finishing windows measure and cost, and
`way_verdict_census` counts its ways by verdict. Tests that need content read
`RETRO_MUGEN_CONTENT` and are skipped without it; with `RETRO_MUGEN_REQUIRE_CONTENT` set they fail
instead. The finishing-move test also reads a game with windows from `RETRO_MUGEN_WINDOW_GAME`.

## How to see what it was thinking

On desktops, when started with `--play-logs`, the game writes a play log of each match, in
the game's folder of saved data; the root README's [Play logs](../../README.md#play-logs) section says where and how to send them.
A log is text, one JSON object a line ([`play_log.rs`](../retro-mugen-game/src/play_log.rs) documents
every field): what each person held, tick by tick; the players' states and life; each decision
of a computer player (the situation, what it chose, against which enemy, what it expected,
whether its level picked a runner-up or its hands slipped, whether an attack was resting or it
hesitated); what each action came to; each try at recovering from a fall; at each round's end,
what it has learned of each enemy's habits; and, when the match is won, what it saw each
enemy's moves do. A log names no device and no person. Only desktops record logs, and demo
matches aren't recorded.

## Map of the source files

| Group | File | What it holds |
|---|---|---|
| Seeing | [`sight.rs`](src/sight.rs) | Everything a computer player is told on one tick. |
| | [`delayed_sights.rs`](src/delayed_sights.rs) | The last 32 ticks of each enemy and of the hazards, read late: each tick's in the place its tick says, and of the hazards only the places that held something. |
| | [`enemy_identity.rs`](src/enemy_identity.rs), [`enemy_record.rs`](src/enemy_record.rs) | A name for each enemy, and everything kept of it. |
| | [`own_ticks.rs`](src/own_ticks.rs), [`own_events.rs`](src/own_events.rs) | Its own recent ticks, and what happened to its body, with the delay before it can choose by it. |
| | [`situation.rs`](src/situation.rs) | What the late sight means now: distance, threats, openings; and `TickReading`, the part of it a tick that weighs nothing goes by. |
| | [`commitment.rs`](src/commitment.rs), [`tactical_context.rs`](src/tactical_context.rs), [`past_situations.rs`](src/past_situations.rs) | The seven things an opponent may begin, the eight situations, and which situation a late sight belongs to. |
| | [`seen_window.rs`](src/seen_window.rs) | The opponent seen held in a finishing window. |
| Knowing the characters | [`character_brief.rs`](src/character_brief.rs), [`character_briefs.rs`](src/character_briefs.rs) | A catalog boiled down: each kind of attack told by its quickest, longest and heaviest real moves, and the tables the expected moves are worked out from; prepared once for each of a fight's characters and lent to the seats. |
| | [`way_verdicts.rs`](src/way_verdicts.rs) | The verdict of each way into a move in this fight, worked out again only when what it goes by changes. |
| | [`move_reading.rs`](src/move_reading.rs) | Which numbers stand for a move it sees: watched, from the files, or a cautious guess. |
| | [`expected_moves.rs`](src/expected_moves.rs) | Which moves the opponent is expected to use for each kind of attack, from tables of the catalog by state and by kind (`CatalogTables`), whatever its size; dividing in 32 bits where the numbers fit. The working out as it was is kept in [`expected_moves/`](src/expected_moves/) as the tests' reference. |
| Deciding | [`planner.rs`](src/planner.rs) | Lists, scores and picks options. |
| | [`planner/`](src/planner/) | Where a move can be made from (`standpoint`, with the question put to the columns of the ways), slipped motions (`slips`), what a plain action meets counted as sets of ticks (`plain_ticks`), strings, shot paths, modes (`mode_plans`), the caution filter. |
| | [`exchange.rs`](src/exchange.rs) | What two moves started about the same time come to. |
| | [`action.rs`](src/action.rs), [`shares.rs`](src/shares.rs) | The options and plans; the chances outcomes are weighed by. |
| | [`willingness.rs`](src/willingness.rs), [`caution.rs`](src/caution.rs) | Hesitation below level 8; the allowance for caution. |
| | [`approach_plan.rs`](src/approach_plan.rs) | Coming in on an enemy that keeps firing. |
| | [`recent_starts.rs`](src/recent_starts.rs), [`other_outcomes.rs`](src/other_outcomes.rs), [`planner/press_markers.rs`](src/planner/press_markers.rs), [`markers_out.rs`](src/markers_out.rs) | The rule against repeating one attack, worked out in place once a decision, and the check of what its presses leave for its own states to read. |
| | [`planner/measured_jump_ins.rs`](src/planner/measured_jump_ins.rs) | Whether a jump-in reaches, from what its rehearsal measured. |
| | [`planner/finishers.rs`](src/planner/finishers.rs), [`finishing_episodes.rs`](src/finishing_episodes.rs) | A finishing move weighed with what was measured of it; what became of each window seen. |
| | [`unseen.rs`](src/unseen.rs) | What the opponent may have begun since it last saw him. |
| | [`planner/landing_exposure.rs`](src/planner/landing_exposure.rs) | The price of a take-off's landing. |
| | [`difficulty.rs`](src/difficulty.rs) | The eight levels. |
| Learning | [`opponent_habits.rs`](src/opponent_habits.rs) | The opponent's habits by situation. |
| | [`move_watch.rs`](src/move_watch.rs), [`watched_moves.rs`](src/watched_moves.rs), [`commitments_seen.rs`](src/commitments_seen.rs) | Following the opponent's moves, what they were seen to do, and the last things it began. |
| | [`experience.rs`](src/experience.rs) | What its own moves did, and how far off its scores were. |
| | [`contact.rs`](src/contact.rs), [`own_attempts.rs`](src/own_attempts.rs) | How often its own attacks touched, against what their reach promised. |
| | [`fall_costs.rs`](src/fall_costs.rs) | What recovering from falls has cost it. |
| | [`landing_rates.rs`](src/landing_rates.rs) | How often this opponent meets its landings. |
| Acting | [`execution.rs`](src/execution.rs), [`held_directions.rs`](src/held_directions.rs), [`held_changes.rs`](src/held_changes.rs) | Pressing a plan's buttons and checking the move came out, from the tick's `Footing`, which a glance gives as well as a whole situation; the directions held lately, and every change of buttons. |
| | [`fall_recovery.rs`](src/fall_recovery.rs) | The reflex that presses out of a fall. |
| | [`computer_player.rs`](src/computer_player.rs) | One whole computer player: takes a sight each tick, returns buttons; glances at every enemy, and reads the whole situations only on a tick that weighs something. |
| Seating | [`computer_seat.rs`](src/computer_seat.rs) | The seats a fight's computer players sit in: each builds its player's sight from the fight, its floats turned into integers through `mugen-geometry`'s truncations, and holds its buttons for it. |
| | [`fight_readings.rs`](src/fight_readings.rs) | What a sight reads off the fight's players, explods, projectiles, pauses and bars, worked out here. |
| | [`rehearsal.rs`](src/rehearsal.rs), [`rehearsal/`](src/rehearsal/) | The rehearsal that measures a character's moves before its first fight, and its finishing windows last. |
| | [`habits_of_people.rs`](src/habits_of_people.rs) | What the computer keeps of people between fights. |
| Measuring | [`player_notes.rs`](src/player_notes.rs) | What play logs read of a decision. |
| | [`weighed_decision.rs`](src/weighed_decision.rs), [`outcome_parts.rs`](src/outcome_parts.rs) | For harnesses that judge the planner; no game uses them. |
| | [`life_scale.rs`](src/life_scale.rs), [`divisor.rs`](src/divisor.rs), [`quotient.rs`](src/quotient.rs) | Life in thousandths of a bar; division made cheap on slow processors; a 64-bit division made in 32 bits where both numbers fit. |

Outside this crate, the fight asks for the computer's buttons through
[`button_source.rs`](../mugen-fight/src/button_source.rs), and the catalog is built in
[`move_catalog_builder.rs`](../mugen-characters/src/move_catalog_builder.rs), with what each way
asks of the fight in [`way_conditions.rs`](../mugen-characters/src/way_conditions.rs) and the
candidates for finishing windows in
[`finishing_windows.rs`](../mugen-characters/src/finishing_windows.rs). Worked out there once the
moves are laid out, and again when a rehearsal adds moves: what any way of each move asks at the
least, a column a property in runs of sixteen moves
([`way_columns.rs`](../mugen-characters/src/way_columns.rs)), and which moves are made by the
same frames from the same stance and what the last frame of each motion holds
([`button_columns.rs`](../mugen-characters/src/button_columns.rs)). A press's entries
([`press_entries.rs`](../mugen-characters/src/press_entries.rs)) know at load what their ways
read, keep where those of -1 start, and share with the press before them the entries of -3 and
-2 both meet alike; a reading of -1 stops once the press can't be told.
[`truncation.rs`](../mugen-geometry/src/truncation.rs) in `mugen-geometry` turns floats into
integers as `as` does, on their bits in WebAssembly.
The computer plays from outside the fight, as a person does: its seats live here and not in
the fight's state.

## Further reading

The published work the code cites:

- F. Lu, K. Yamamoto, L. H. Nomura, S. Mizuno, Y. Lee and R. Thawonmas, "Fighting game
  artificial intelligence competition platform", IEEE 2nd Global Conference on Consumer
  Electronics, 2013; and S. Yoshida, M. Ishihara, T. Miyazaki, Y. Nakagawa, T. Harada and
  R. Thawonmas, "Application of Monte-Carlo tree search in a fighting game AI", IEEE 5th
  Global Conference on Consumer Electronics, 2016: delayed observation, and weighing actions
  against an opponent's likely answers.
- G. W. Brown, "Iterative solution of games by fictitious play", in *Activity Analysis of
  Production and Allocation*, Wiley, 1951; D. Fudenberg and D. K. Levine, *The Theory of
  Learning in Games*, MIT Press, 1998, chapter 2: counting an opponent's choices beside a prior.
- A. Gelman et al., *Bayesian Data Analysis*, 3rd edition, CRC Press, 2013, chapter 5: each
  situation's shares drawn toward the opponent's play overall.
- I. J. Good, "The population frequencies of species and the estimation of population
  parameters", *Biometrika* 40, 1953: the share kept for moves not yet seen.
- A. P. Dawid, "Statistical theory: the prequential approach", *Journal of the Royal
  Statistical Society A* 147, 1984: using a correction only as far as it predicted well.

## Glossary

| Word | Meaning |
|---|---|
| Tick | One step of the fight; 60 a second. |
| Start-up | The ticks from pressing an attack until it can hit. |
| Active ticks | The ticks during which an attack can hit. |
| Recovery | The ticks after an attack during which its owner can't act; open to a counterattack. |
| Guard | Blocking by holding back. Low attacks must be guarded crouching, overheads standing; in the air, only what can be guarded there is. A guarded hit may still take a little (chip). |
| Low, overhead | An attack that must be guarded crouching; one that must be guarded standing. |
| Sweep | A low kick that knocks down. |
| Punish | Hitting someone during their recovery. |
| Knock-down, fall | Being knocked off one's feet; many characters can recover in the air or as they land. |
| Jump-in | Jumping at the opponent and attacking on the way down. |
| Zoning | Keeping the opponent away with shots and long attacks. |
| Projectile, shot | Something an attack fires that travels on its own. |
| Helper | A separate object a character makes, often a projectile, beam or partner. |
| Special | A move entered with a motion, such as a quarter circle and a button. |
| Super | A strong special that costs power from the power bar. |
| Motion | A move's buttons held over more than one frame, such as down, down-forward, forward, punch. |
| Cancel | The next move pressed while its player is still in the move before, cutting that move short. What players call a *link*, a move pressed once the one before is fully over, is simply a new decision made with control. |
| String | A planned sequence of presses, made whether it hits, is guarded or misses. |
| Combo | What a string is when every hit is guaranteed. |
| Mode | A lasting condition a move puts a character in, such as flight, a transformation or a stance, in which it has other moves. |
| Finishing window, finisher | A state a game holds a beaten fighter in until it dies, and a move the winner may enter there by a command to end the round its own way. |
| State | M.U.G.E.N's unit of character behaviour; each has a number. |
