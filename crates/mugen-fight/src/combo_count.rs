//! What feeds the combo counters: each side's hits as they land, whether its combo goes on, and
//! whether it did damage.

use mugen_expressions::cell;

use crate::being_hit::KNOCKED_OUT_STATE;
use crate::fight_tick::FightWorld;
use crate::team::other_side;
use crate::SIDE_COUNT;

impl FightWorld<'_> {
    /// `hits` more for `slot`'s side: hits landed, a reversal, or `HitAdd`.
    pub(crate) fn count_combo_hits(&mut self, slot: usize, hits: i32) {
        let side = self.players[slot].side;
        let count = &mut self.combo_hits[side];
        count.added = count.added.saturating_add(hits);
    }

    /// `target` is about to lose `taken` of its life: its attackers' combo did damage, if `target`
    /// is in one and has life left. Follows Ikemen-GO.
    pub(crate) fn count_combo_damage(&mut self, target: usize, taken: i32) {
        let player = &self.players[target];
        if taken > 0 && player.life() > 0 && player.get_hit.received_hits > 0 {
            self.combo_hits[other_side(player.side)].damaged = true;
        }
    }

    /// Whether each side's combo goes on: while a player or a helper of the other side has hits
    /// received in its current combo, and is alive or not yet lying knocked out. What it received
    /// starts again when it guards or stops being hit. Follows Ikemen-GO, which looks once players
    /// have run and before the tick's attacks land, so that a player hit again on the very tick it
    /// stops being hit is in a new combo.
    pub(crate) fn see_combos_go_on(&mut self) {
        for side in 0..SIDE_COUNT {
            let goes_on = (0..self.players.reach()).any(|slot| {
                let player = &self.players[slot];
                player.in_use
                    && player.side == other_side(side)
                    && player.get_hit.received_hits > 0
                    && (player.cells[cell::ALIVE] != 0 || player.state_number() != KNOCKED_OUT_STATE)
            });
            self.combo_hits[side].goes_on = goes_on;
        }
    }
}
