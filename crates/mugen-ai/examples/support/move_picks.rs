//! [`MovePicks`]: the moves of a character's catalog the scripted opponents play with, picked
//! by what the catalog says of them and by nothing else, so that every character has them
//! without a line written for it.

use mugen_characters::{AttackKind, AttackProfile, MoveCatalog, MoveProfile, Stance};

/// How many of the longest attacks on the ground are kept, of the quick ones, of the ranged
/// moves, and of the attacks made in the air.
pub const LONGEST_KEPT: usize = 8;
pub const QUICK_KEPT: usize = 4;
pub const RANGED_KEPT: usize = 8;
pub const AIR_KEPT: usize = 4;
/// A normal attack that starts within this many ticks is one to poke with.
const QUICK_STARTUP: i32 = 8;

/// A move picked: its place in the catalog, how far forward it reaches from its player's
/// axis, in game units, and the power it takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PickedMove {
    pub index: u16,
    pub reach: i32,
    pub power_cost: i32,
}

/// The moves a script plays with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MovePicks {
    /// The catalog they were picked from.
    pub digest: u64,
    pub picked: bool,
    /// How many moves the catalog has.
    pub move_count: u16,
    /// Strikes made on the ground by someone standing free, at no cost: the longest forward
    /// reach first.
    pub longest: [Option<PickedMove>; LONGEST_KEPT],
    /// Those of them that start quickly, the longest first: the ones to poke with.
    pub quick: [Option<PickedMove>; QUICK_KEPT],
    /// Everything that fires, made on the ground by someone standing free.
    pub ranged: [Option<PickedMove>; RANGED_KEPT],
    /// Strikes made in the air.
    pub air: [Option<PickedMove>; AIR_KEPT],
    /// The two strikes on the ground at no cost that deal least, and the move on
    /// the ground that deals most, whatever it costs, with its state.
    pub lightest: [Option<PickedMove>; 2],
    pub reserved: Option<PickedMove>,
    pub reserved_state: i32,
}

impl MovePicks {
    pub fn of(catalog: &MoveCatalog) -> Self {
        let mut picks = Self {
            digest: catalog.digest(),
            picked: true,
            move_count: catalog.moves().len() as u16,
            ..Self::default()
        };
        let mut on_the_ground: Vec<(PickedMove, &AttackProfile)> = Vec::new();
        let mut ranged = 0;
        let mut air = 0;
        let mut any_ground: Vec<(PickedMove, i32, i32)> = Vec::new();
        for (index, profile) in catalog.moves().iter().enumerate() {
            let Some(attack) = catalog.attack_of(profile) else {
                continue;
            };
            if !profile.role.attacks() || !starts_from_control(catalog, profile) {
                continue;
            }
            let picked = PickedMove {
                index: index as u16,
                reach: attack.reach.front,
                power_cost: profile.power_cost,
            };
            if matches!(profile.stance, Stance::Standing | Stance::Crouching)
                && matches!(attack.kind, AttackKind::Strike | AttackKind::Projectile)
            {
                any_ground.push((picked, attack.damage, profile.state));
            }
            match (attack.kind, profile.stance) {
                (AttackKind::Strike, Stance::Air) if air < AIR_KEPT => {
                    picks.air[air] = Some(picked);
                    air += 1;
                }
                (AttackKind::Projectile, Stance::Standing | Stance::Crouching) if ranged < RANGED_KEPT => {
                    picks.ranged[ranged] = Some(picked);
                    ranged += 1;
                }
                (AttackKind::Strike, Stance::Standing | Stance::Crouching) if profile.power_cost == 0 => {
                    on_the_ground.push((picked, attack));
                }
                _ => {}
            }
        }
        let mut lights: Vec<(PickedMove, i32, i32)> = on_the_ground
            .iter()
            .filter(|(_, attack)| attack.damage > 0)
            .map(|(picked, attack)| (*picked, attack.damage, attack.startup))
            .collect();
        lights.sort_by_key(|(picked, damage, startup)| (*damage, *startup, picked.index));
        for (kept, (picked, _, _)) in picks.lightest.iter_mut().zip(&lights) {
            *kept = Some(*picked);
        }
        let heaviest = any_ground
            .iter()
            .filter(|(picked, _, _)| !picks.lightest.contains(&Some(*picked)))
            .max_by_key(|(picked, damage, _)| (*damage, -(picked.index as i32)));
        if let Some((picked, _, state)) = heaviest {
            picks.reserved = Some(*picked);
            picks.reserved_state = *state;
        }
        // The longest first; of two as long, the one written first.
        on_the_ground.sort_by_key(|(picked, _)| (-picked.reach, picked.index));
        for (kept, (picked, _)) in picks.longest.iter_mut().zip(&on_the_ground) {
            *kept = Some(*picked);
        }
        let quick = on_the_ground
            .iter()
            .filter(|(_, attack)| attack.startup <= QUICK_STARTUP);
        for (kept, (picked, _)) in picks.quick.iter_mut().zip(quick) {
            *kept = Some(*picked);
        }
        picks
    }

    /// How far forward the character's quick strikes on the ground reach: its longest strike's
    /// reach when none is quick.
    pub fn quick_reach(&self) -> i32 {
        self.quick[0].or(self.longest[0]).map_or(0, |poke| poke.reach)
    }
}

/// Whether `profile` can be made by someone standing free, rather than only after another
/// move: one of its ways names no state it has to be made from, doesn't wait for a move to
/// touch, and doesn't ask for no control. A way whose triggers don't say whether it needs
/// control counts, as the planner counts it.
pub fn starts_from_control(catalog: &MoveCatalog, profile: &MoveProfile) -> bool {
    catalog
        .ways_of(profile)
        .iter()
        .any(|way| way.control != Some(false) && way.allowed_count == 0 && !way.after_contact)
}
