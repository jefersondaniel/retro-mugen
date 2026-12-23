---
title: Expressions
description: The expression language that triggers and controller parameters are written in, as retro-mugen reads it.
sidebar:
  order: 0
---

An expression is a condition or a calculation in a state file. You write expressions after
`trigger1 =` and in most controller parameters. Each one gives a number:

```ini
[State 200, Hit]
type = HitDef
trigger1 = AnimElem = 3 && P2BodyDist X < 30
damage = 30 + (var(10) * 2)
```

In this example, the first expression is true when the third element of the animation starts and
less than 30 units separate the two fighters' bodies. The units are those of the character's own
[coordinates](units/). The second one calculates the damage: 30, plus twice the value of variable
10.

Names such as `AnimElem` and `P2BodyDist X` are **triggers**. Each one has a page under
[Triggers](../triggers/).

retro-mugen reads the expressions of M.U.G.E.N 1.1, with a few additions from Ikemen-GO.

## Find the page you need

| Page | What it covers |
|---|---|
| [Literals](literals/) | Numbers and text written in an expression |
| [Types](types/) | Ints, floats, and how one becomes the other |
| [Operators](operators/) | Every operator, and which binds tighter |
| [Bottom](bottom/) | The value an expression gives when it can't give a number |
| [Assignment](assignment/) | `:=`, which writes a variable from inside an expression |
| [Functions](functions/) | `IfElse`, `Cond` and the maths functions |
| [Redirection](redirection/) | Asking about another player: `parent, Life` |
| [Trigger lines](trigger-lines/) | How `triggerall` and `triggerN` lines are read, and what happens when the engine can't read one |
| [Parameters](parameters/) | Expressions in controller parameters |
| [Units](units/) | The coordinates used for distances and speeds |
| [Old-style triggers](old-style-triggers/) | `AnimElem`, `TimeMod`, `StateType` and the other triggers with their own syntax |

## Names

- Trigger, function and redirection names ignore case: `animtime`, `AnimTime` and `ANIMTIME` are the
  same.
- Spaces between the parts of an expression don't matter: `Vel X` and `Vel   X` are the same.
- A name the engine doesn't know stops the expression from loading, with the warning
  `invalid trigger: name`. The controller it is in is left out of its state; see [Trigger
  lines](trigger-lines/).
- An expression nested more than 256 levels deep doesn't load.

**Source:** [`mugen-expressions/src/tree_builder.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-expressions/src/tree_builder.rs#L20-L370)
