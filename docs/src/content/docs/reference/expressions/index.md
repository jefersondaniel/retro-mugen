---
title: Expressions
description: The expression language that triggers and controller parameters are written in, as retro-mugen reads it.
sidebar:
  order: 0
---

An expression is the small formula a state file writes after `trigger1 =`, and in most controller
parameters. It asks about the fight, works something out, and gives a number:

```ini
[State 200, Hit]
type = HitDef
trigger1 = AnimElem = 3 && P2BodyDist X < 30
damage = 30 + (var(10) * 2)
```

retro-mugen reads the language of M.U.G.E.N 1.1, with a few Ikemen-GO extras. Each page below
covers one part of it.

| Page | What it covers |
|---|---|
| [Literals](literals/) | Numbers and text written in an expression |
| [Types](types/) | Ints, floats, and how one becomes the other |
| [Operators](operators/) | Every operator, and which binds tighter |
| [Bottom](bottom/) | The value an expression gives when it can't give a number |
| [Assignment](assignment/) | `:=`, which writes a variable from inside an expression |
| [Functions](functions/) | `IfElse`, `Cond` and the maths functions |
| [Redirection](redirection/) | Asking about another player: `parent, Life` |
| [Trigger lines](trigger-lines/) | How `triggerall` and `triggerN` lines are read, and what a broken one costs |
| [Parameters](parameters/) | Expressions in controller parameters |
| [Units](units/) | The coordinates lengths and speeds are read in |
| [Old-style triggers](old-style-triggers/) | `AnimElem`, `TimeMod`, `StateType` and the other triggers with their own syntax |

The triggers themselves, such as `Time`, `Vel X` or `Const`, have a page each under
[Triggers](../triggers/).

## Names

- Trigger, function and redirection names ignore case: `animtime`, `AnimTime` and `ANIMTIME`
  are the same.
- Spaces between the parts of an expression don't matter: `Vel X` and `Vel   X` are the same.
- A name the engine doesn't know stops the expression from loading, with the warning
  `invalid trigger: name`. The controller it is in is left out of its state; see
  [Trigger lines](trigger-lines/).
- An expression nested more than 256 levels deep doesn't load.

**Source:** [`mugen-expressions/src/tree_builder.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-expressions/src/tree_builder.rs#L20-L370)
