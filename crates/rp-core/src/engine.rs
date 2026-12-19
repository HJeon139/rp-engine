//! The engine is the only authority: front ends and models send commands, the engine validates them, rolls the
//! dice and answers with events. A rejected command changes nothing.

use crate::dice::{Advantage, D20Roll, RollResult, d20};
use crate::rng::Rng;
use crate::state::{Actor, ActorId, Pos, Side, State, TurnBudget};

/// Something an actor asks to do. A model may propose one; it never decides the outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Walk to a square within the movement left.
    Move {
        /// Who moves; must be the current actor.
        actor: ActorId,
        /// Where to.
        to: Pos,
    },
    /// A melee attack on an adjacent actor.
    Attack {
        /// Who attacks; must be the current actor.
        attacker: ActorId,
        /// Who is attacked.
        target: ActorId,
    },
    /// Hand the turn to the next actor still standing.
    EndTurn {
        /// Who ends; must be the current actor.
        actor: ActorId,
    },
}

/// What happened, in order. The front end animates these; the narrator voices them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Initiative was rolled for an actor.
    Initiative {
        /// Who rolled.
        actor: ActorId,
        /// The roll, faces shown.
        roll: D20Roll,
    },
    /// A turn began.
    TurnStarted {
        /// Whose turn.
        actor: ActorId,
        /// Round number, from 1.
        round: u32,
    },
    /// An actor moved.
    Moved {
        /// Who.
        actor: ActorId,
        /// From where.
        from: Pos,
        /// To where.
        to: Pos,
    },
    /// An attack roll was made.
    AttackRolled {
        /// Who attacked.
        attacker: ActorId,
        /// Who was attacked.
        target: ActorId,
        /// The d20, faces shown.
        roll: D20Roll,
        /// Whether it hit.
        hit: bool,
    },
    /// Damage was dealt.
    Damaged {
        /// Who took it.
        target: ActorId,
        /// The damage roll, faces shown.
        roll: RollResult,
        /// Hit points left.
        hp: i32,
    },
    /// An actor dropped to zero hit points.
    Downed {
        /// Who.
        actor: ActorId,
    },
    /// One side is all down.
    CombatEnded {
        /// The side left standing.
        winner: Side,
    },
}

/// Why a command was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejection {
    /// The encounter is over.
    CombatOver,
    /// It is someone else's turn.
    NotYourTurn,
    /// No actor has that id.
    NoSuchActor,
    /// The target is already down.
    TargetDown,
    /// Attacking your own side is not allowed in this slice.
    SameSide,
    /// The square is further than the movement left.
    TooFar {
        /// Squares needed.
        needed: u32,
        /// Squares left.
        left: u32,
    },
    /// Someone stands there.
    Occupied,
    /// The target is not adjacent.
    OutOfReach,
    /// The action is already spent this turn.
    NoActionLeft,
}

/// An encounter: state, its seeded dice, and the commands applied so far.
#[derive(Clone, Debug)]
pub struct Engine {
    state: State,
    rng: Rng,
    log: Vec<Command>,
}

impl Engine {
    /// Start an encounter: roll initiative and begin the first turn.
    ///
    /// # Panics
    /// If `actors` is empty.
    pub fn start(actors: Vec<Actor>, seed: u64) -> (Self, Vec<Event>) {
        assert!(!actors.is_empty(), "an encounter needs actors");
        let mut rng = Rng::new(seed);
        let rolls: Vec<D20Roll> = actors
            .iter()
            .map(|a| d20(&mut rng, a.initiative_bonus, Advantage::Normal))
            .collect();
        let mut order: Vec<ActorId> = (0..actors.len()).collect();
        // Highest total first; ties go to the higher bonus, then to listing order, so the result is deterministic.
        order.sort_by_key(|&id| {
            (
                std::cmp::Reverse(rolls[id].total),
                std::cmp::Reverse(actors[id].initiative_bonus),
                id,
            )
        });
        let mut events: Vec<Event> = rolls
            .into_iter()
            .enumerate()
            .map(|(actor, roll)| Event::Initiative { actor, roll })
            .collect();
        let state = State {
            actors,
            order,
            turn: 0,
            round: 1,
            budget: TurnBudget::default(),
            winner: None,
        };
        let mut engine = Self {
            state,
            rng,
            log: Vec::new(),
        };
        engine.begin_turn(&mut events);
        (engine, events)
    }

    /// The state, read-only.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Every accepted command, in order: with the seed, enough to replay the encounter.
    pub fn log(&self) -> &[Command] {
        &self.log
    }

    /// Validate and apply a command.
    ///
    /// # Errors
    /// A [`Rejection`] when the command breaks a rule; the state is then unchanged.
    pub fn apply(&mut self, command: Command) -> Result<Vec<Event>, Rejection> {
        if self.state.winner.is_some() {
            return Err(Rejection::CombatOver);
        }
        let events = match command {
            Command::Move { actor, to } => self.move_actor(actor, to)?,
            Command::Attack { attacker, target } => self.attack(attacker, target)?,
            Command::EndTurn { actor } => self.end_turn(actor)?,
        };
        self.log.push(command);
        Ok(events)
    }

    fn check_turn(&self, actor: ActorId) -> Result<(), Rejection> {
        if actor >= self.state.actors.len() {
            return Err(Rejection::NoSuchActor);
        }
        if actor != self.state.current() {
            return Err(Rejection::NotYourTurn);
        }
        Ok(())
    }

    fn move_actor(&mut self, actor: ActorId, to: Pos) -> Result<Vec<Event>, Rejection> {
        self.check_turn(actor)?;
        let from = self.state.actors[actor].pos;
        let needed = from.distance(to);
        let left = self.state.budget.movement;
        if needed > left {
            return Err(Rejection::TooFar { needed, left });
        }
        if self.state.occupied(to, actor) {
            return Err(Rejection::Occupied);
        }
        self.state.actors[actor].pos = to;
        self.state.budget.movement -= needed;
        Ok(vec![Event::Moved { actor, from, to }])
    }

    fn attack(&mut self, attacker: ActorId, target: ActorId) -> Result<Vec<Event>, Rejection> {
        self.check_turn(attacker)?;
        let (a, t) = (
            &self.state.actors[attacker],
            self.state
                .actors
                .get(target)
                .ok_or(Rejection::NoSuchActor)?,
        );
        if !t.is_up() {
            return Err(Rejection::TargetDown);
        }
        if a.side == t.side {
            return Err(Rejection::SameSide);
        }
        if a.pos.distance(t.pos) > 1 {
            return Err(Rejection::OutOfReach);
        }
        if !self.state.budget.action {
            return Err(Rejection::NoActionLeft);
        }
        let (bonus, damage, ac) = (a.attack_bonus, a.damage, t.ac);
        self.state.budget.action = false;
        let roll = d20(&mut self.rng, bonus, Advantage::Normal);
        // A natural 20 always hits and a natural 1 always misses, as in 5e.
        let hit = roll.is_critical() || (!roll.is_fumble() && roll.total >= ac);
        let critical = roll.is_critical();
        let mut events = vec![Event::AttackRolled {
            attacker,
            target,
            roll,
            hit,
        }];
        if hit {
            self.deal_damage(target, damage, critical, &mut events);
        }
        Ok(events)
    }

    fn deal_damage(
        &mut self,
        target: ActorId,
        damage: crate::dice::Dice,
        critical: bool,
        events: &mut Vec<Event>,
    ) {
        let dice = if critical {
            crate::dice::Dice {
                count: damage.count * 2,
                ..damage
            }
        } else {
            damage
        };
        let roll = dice.roll(&mut self.rng);
        let t = &mut self.state.actors[target];
        t.hp = (t.hp - roll.total.max(0)).max(0);
        let hp = t.hp;
        events.push(Event::Damaged { target, roll, hp });
        if hp == 0 {
            events.push(Event::Downed { actor: target });
            if let Some(winner) = self.state.last_side_standing() {
                self.state.winner = Some(winner);
                events.push(Event::CombatEnded { winner });
            }
        }
    }

    fn end_turn(&mut self, actor: ActorId) -> Result<Vec<Event>, Rejection> {
        self.check_turn(actor)?;
        let mut events = Vec::new();
        self.advance(&mut events);
        Ok(events)
    }

    /// Move to the next actor still standing, wrapping into a new round.
    fn advance(&mut self, events: &mut Vec<Event>) {
        let n = self.state.order.len();
        for _ in 0..n {
            self.state.turn += 1;
            if self.state.turn == n {
                self.state.turn = 0;
                self.state.round += 1;
            }
            if self.state.actors[self.state.current()].is_up() {
                break;
            }
        }
        self.begin_turn(events);
    }

    fn begin_turn(&mut self, events: &mut Vec<Event>) {
        let actor = self.state.current();
        self.state.budget = TurnBudget {
            movement: self.state.actors[actor].speed,
            action: true,
        };
        events.push(Event::TurnStarted {
            actor,
            round: self.state.round,
        });
    }
}
