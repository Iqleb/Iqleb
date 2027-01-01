use std::time::Duration;

use super::*;

const NONE: isize = 0;
const OWN: isize = 1;
const OTHER: isize = 2;

fn looks_until_decided(lost: [bool; LOOKS]) -> (bool, usize) {
    let mut looks = 0;
    let decided = stays(
        || {
            looks += 1;
            lost[looks - 1]
        },
        Duration::ZERO,
    );
    (decided, looks)
}

#[test]
fn a_keyboard_that_stays_away_is_taken_back() {
    assert_eq!(looks_until_decided([true; LOOKS]), (true, LOOKS));
}

#[test]
fn a_keyboard_that_comes_back_by_itself_is_left_alone() {
    for back in 0..LOOKS {
        let mut lost = [true; LOOKS];
        lost[back] = false;

        assert_eq!(looks_until_decided(lost), (false, back + 1));
    }
}

#[test]
fn the_page_misses_the_keyboard_only_while_its_window_is_in_front() {
    let lost = |in_page, front| page_lost_keyboard(|| in_page, || front, OWN, Duration::ZERO);

    assert!(lost(false, OWN));
    for (in_page, front) in [(true, OWN), (false, OTHER), (false, NONE)] {
        assert!(!lost(in_page, front), "{in_page} {front}");
    }
}

#[test]
fn a_dialog_leaves_the_front_to_a_window_that_has_it_or_was_clicked() {
    let empty = |front, clicked| front_left_empty(|| front, || clicked, OWN, Duration::ZERO);

    assert!(empty(NONE, OWN));
    for (front, clicked) in [(NONE, OTHER), (NONE, NONE), (OTHER, OWN), (OWN, OWN)] {
        assert!(!empty(front, clicked), "{front} {clicked}");
    }
}
