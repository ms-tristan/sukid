//! A player getting up from the floor stays there, whatever it presses, until it stands; then it walks.

use super::*;

#[test]
fn a_player_gets_up_in_its_time_then_walks() {
    let forward = PlayerInput::new(Vec2::NEG_Y, Actions::RUN | Actions::JUMP);
    let waking = PlayerState {
        traversal: Traversal::Waking(0),
        ..on_avenue()
    };
    let up = run(forward, waking, usize::from(GET_UP_TICKS) - 1);
    assert_eq!(up.position.0, START);
    assert_eq!(up.traversal, Traversal::Waking(GET_UP_TICKS - 1));
    let stood = tick(forward, up);
    assert_eq!(stood.traversal, Traversal::Free);
    assert!(run(forward, stood, 8).position.0.z < START.z - 0.5);
}
