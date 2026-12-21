//! [`is_common_guard_state`]: the states of `common1.cns` that count as guarding.

/// Starting to guard, guarding standing, crouching and in the air, ending it, and shaking or
/// pushed by a guarded hit: the documentation's common states, and Ikemen-GO's. The stock
/// `common1.cns` speaks of states 120 to 155, which is wider than what counts: the numbers between
/// these are a character's own to use, and don't guard.
const COMMON_GUARD_STATES: [i32; 11] = [120, 130, 131, 132, 140, 150, 151, 152, 153, 154, 155];

/// Whether `state` is one of the common states a player guards in.
pub fn is_common_guard_state(state: i32) -> bool {
    COMMON_GUARD_STATES.contains(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_common_states_of_guarding_count() {
        for state in [120, 130, 131, 132, 140, 150, 151, 152, 153, 154, 155] {
            assert!(is_common_guard_state(state), "{state}");
        }
        for state in (121..=129).chain(133..=139).chain(141..=149) {
            assert!(!is_common_guard_state(state), "{state}");
        }
        for state in [0, 119, 156, 5000] {
            assert!(!is_common_guard_state(state), "{state}");
        }
    }
}
