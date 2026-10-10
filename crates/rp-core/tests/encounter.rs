//! A whole encounter through the public API: determinism, replay and rule enforcement.

use rp_core::{Actor, Command, Dice, Engine, Event, Pos, Rejection, Side};

fn actor(name: &str, side: Side, pos: Pos) -> Actor {
    Actor {
        name: name.to_owned(),
        side,
        hp: 12,
        max_hp: 12,
        ac: 12,
        attack_bonus: 4,
        damage: Dice::new(1, 8, 2),
        initiative_bonus: 2,
        speed: 6,
        pos,
    }
}

fn party() -> Vec<Actor> {
    vec![
        actor("Cat", Side::Party, Pos::new(0, 0)),
        actor("Rat", Side::Foes, Pos::new(5, 0)),
    ]
}

/// A simple bot: walk next to the foe, attack, end the turn. Returns every event until someone wins.
fn fight(seed: u64) -> (Engine, Vec<Event>) {
    let (mut engine, mut events) = Engine::start(party(), seed);
    for _ in 0..200 {
        if engine.state().winner.is_some() {
            break;
        }
        let me = engine.state().current();
        let foe = 1 - me;
        let target = engine.state().actors[foe].pos;
        let step = Pos::new(
            target.x - (target.x - engine.state().actors[me].pos.x).signum(),
            target.y,
        );
        if engine.state().actors[me].pos.distance(target) > 1 {
            events.extend(
                engine
                    .apply(Command::Move {
                        actor: me,
                        to: step,
                    })
                    .unwrap(),
            );
        }
        if engine.state().winner.is_none() {
            events.extend(
                engine
                    .apply(Command::Attack {
                        attacker: me,
                        target: foe,
                    })
                    .unwrap(),
            );
        }
        if engine.state().winner.is_none() {
            events.extend(engine.apply(Command::EndTurn { actor: me }).unwrap());
        }
    }
    (engine, events)
}

#[test]
fn same_seed_same_fight() {
    let (a, ea) = fight(2026);
    let (b, eb) = fight(2026);
    assert_eq!(ea, eb);
    assert_eq!(a.state().digest(), b.state().digest());
    assert!(a.state().winner.is_some(), "the fight should end");
}

#[test]
fn replaying_the_log_reproduces_the_state() {
    let (played, _) = fight(7);
    let (mut replay, _) = Engine::start(party(), 7);
    for command in played.log() {
        replay.apply(command.clone()).unwrap();
    }
    assert_eq!(replay.state(), played.state());
}

#[test]
fn different_seeds_usually_differ() {
    let digests: std::collections::HashSet<u64> =
        (0..10).map(|s| fight(s).0.state().digest()).collect();
    assert!(digests.len() > 1);
}

#[test]
fn rules_reject_illegal_commands_without_changing_state() {
    let (mut engine, _) = Engine::start(party(), 1);
    let me = engine.state().current();
    let other = 1 - me;
    let before = engine.state().digest();
    assert_eq!(
        engine.apply(Command::EndTurn { actor: other }),
        Err(Rejection::NotYourTurn)
    );
    assert_eq!(
        engine.apply(Command::Attack {
            attacker: me,
            target: other
        }),
        Err(Rejection::OutOfReach)
    );
    assert_eq!(
        engine.apply(Command::Attack {
            attacker: me,
            target: me
        }),
        Err(Rejection::SameSide)
    );
    let far = Pos::new(engine.state().actors[me].pos.x, 40);
    assert!(matches!(
        engine.apply(Command::Move { actor: me, to: far }),
        Err(Rejection::TooFar { .. })
    ));
    let onto = engine.state().actors[other].pos;
    assert_eq!(
        engine.apply(Command::Move {
            actor: me,
            to: onto
        }),
        Err(Rejection::Occupied)
    );
    assert_eq!(
        engine.apply(Command::Attack {
            attacker: me,
            target: 9
        }),
        Err(Rejection::NoSuchActor)
    );
    assert_eq!(engine.state().digest(), before);
    assert!(engine.log().is_empty());
}
