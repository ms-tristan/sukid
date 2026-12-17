//! A player asleep on the floor stays there, whatever it presses; getting up, it stands once
//! it's over, and walks.

use super::*;

#[test]
fn asleep_a_player_stays_put_then_gets_up_in_its_time_and_walks() {
    let forward = PlayerInput::new(Vec2::NEG_Y, Actions::RUN | Actions::JUMP);
    let asleep = PlayerState {
        traversal: Traversal::Asleep,
        ..on_avenue()
    };
    let still = run(forward, asleep, 64);
    assert_eq!(still.position.0, START);
    assert_eq!(still.traversal, Traversal::Asleep);

    let waking = PlayerState {
        traversal: Traversal::Waking(0),
        ..still
    };
    let up = run(forward, waking, usize::from(GET_UP_TICKS) - 1);
    assert_eq!(up.position.0, START);
    assert_eq!(up.traversal, Traversal::Waking(GET_UP_TICKS - 1));
    let stood = tick(forward, up);
    assert_eq!(stood.traversal, Traversal::Free);
    assert!(run(forward, stood, 8).position.0.z < START.z - 0.5);
}
