//! Where a list of fixed room puts what it takes next, which is the order it goes through what it
//! holds: moving, hitting, counting and drawing. Explods, a player's projectiles and its targets
//! are kept in places of a room.

/// How a list chooses the place of what it takes next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlaceChoice {
    /// After everything the list holds, so that what it holds stays in the order it came, whatever
    /// has ended since: a new one never goes before an older one. Follows Ikemen-GO, for the
    /// fight's explods and a player's projectiles and targets alike.
    AfterTheLast,
}

/// What has a place in a list of fixed room. A list keeps what it holds in the order of their
/// places.
pub(crate) trait Placed {
    fn place(&self) -> u16;
    fn set_place(&mut self, place: u16);
}

impl PlaceChoice {
    /// Puts `item` in `items` where this choice says. The room is the caller's to check, so that
    /// this allocates nothing.
    pub(crate) fn insert<T: Placed>(self, items: &mut Vec<T>, mut item: T) {
        match self {
            Self::AfterTheLast => {
                let place = match items.last().map(Placed::place) {
                    None => 0,
                    Some(u16::MAX) => {
                        number_from_the_first(items);
                        items.len() as u16
                    }
                    Some(last) => last + 1,
                };
                item.set_place(place);
                items.push(item);
            }
        }
    }
}

/// Numbers the places of `items` again from 0, in the order they are, once the last place has
/// been taken: a long fight takes more places than there are.
fn number_from_the_first<T: Placed>(items: &mut [T]) {
    for (place, item) in items.iter_mut().enumerate() {
        item.set_place(place as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something with a place, and which one it was.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Item {
        name: char,
        place: u16,
    }

    impl Placed for Item {
        fn place(&self) -> u16 {
            self.place
        }

        fn set_place(&mut self, place: u16) {
            self.place = place;
        }
    }

    fn item(name: char) -> Item {
        Item { name, place: 0 }
    }

    fn names(items: &[Item]) -> String {
        items.iter().map(|item| item.name).collect()
    }

    fn places(items: &[Item]) -> Vec<u16> {
        items.iter().map(Placed::place).collect()
    }

    #[test]
    fn items_added_one_after_another_keep_the_order_they_came() {
        let mut items = Vec::with_capacity(4);
        for name in ['a', 'b', 'c'] {
            PlaceChoice::AfterTheLast.insert(&mut items, item(name));
        }
        assert_eq!(names(&items), "abc");
        assert_eq!(places(&items), [0, 1, 2]);
    }

    #[test]
    fn a_new_item_goes_after_the_last_even_with_earlier_places_free() {
        let mut items = Vec::with_capacity(4);
        for name in ['a', 'b', 'c'] {
            PlaceChoice::AfterTheLast.insert(&mut items, item(name));
        }
        items.retain(|item| item.name != 'a' && item.name != 'b');
        PlaceChoice::AfterTheLast.insert(&mut items, item('d'));
        assert_eq!(names(&items), "cd");
        assert_eq!(places(&items), [2, 3]);
    }

    #[test]
    fn an_emptied_list_starts_again_from_the_first_place() {
        let mut items = vec![Item { name: 'a', place: 7 }];
        items.clear();
        PlaceChoice::AfterTheLast.insert(&mut items, item('b'));
        assert_eq!(places(&items), [0]);
    }

    #[test]
    fn once_the_last_place_is_taken_the_places_are_numbered_again_in_order() {
        let mut items = vec![
            Item { name: 'a', place: 40 },
            Item {
                name: 'b',
                place: u16::MAX,
            },
        ];
        PlaceChoice::AfterTheLast.insert(&mut items, item('c'));
        assert_eq!(names(&items), "abc");
        assert_eq!(places(&items), [0, 1, 2]);
    }
}
