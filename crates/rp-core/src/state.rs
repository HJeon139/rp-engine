//! The game state the engine owns. Front ends and models only read it.

use crate::dice::Dice;

/// A square on the tabletop grid. The renderer may draw it as free movement; rules count squares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    /// Column.
    pub x: i32,
    /// Row.
    pub y: i32,
}

impl Pos {
    /// A square at `(x, y)`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Squares between two positions when diagonals cost one, as in 5e's default grid rule.
    pub fn distance(self, other: Self) -> u32 {
        self.x.abs_diff(other.x).max(self.y.abs_diff(other.y))
    }
}

/// Index of an actor in [`State::actors`]; stable for the whole encounter.
pub type ActorId = usize;

/// Which side an actor fights on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The player's party.
    Party,
    /// Everyone fighting the party.
    Foes,
}

/// A combatant's sheet and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor {
    /// Display name.
    pub name: String,
    /// Party or foes.
    pub side: Side,
    /// Current hit points; zero means downed.
    pub hp: i32,
    /// Hit points when healthy.
    pub max_hp: i32,
    /// Armour class an attack must meet.
    pub ac: i32,
    /// Added to the attack d20.
    pub attack_bonus: i32,
    /// Rolled on a hit; dice double on a critical.
    pub damage: Dice,
    /// Added to the initiative d20.
    pub initiative_bonus: i32,
    /// Squares of movement per turn.
    pub speed: u32,
    /// Where the actor stands.
    pub pos: Pos,
}

impl Actor {
    /// Still on its feet.
    pub fn is_up(&self) -> bool {
        self.hp > 0
    }
}

/// What the current actor has left this turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TurnBudget {
    /// Squares of movement left.
    pub movement: u32,
    /// Whether the action (one attack, for now) is still unspent.
    pub action: bool,
}

/// An encounter in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// Everyone in the fight, indexed by [`ActorId`].
    pub actors: Vec<Actor>,
    /// Turn order, highest initiative first.
    pub order: Vec<ActorId>,
    /// Index into `order` of whose turn it is.
    pub turn: usize,
    /// Completed rounds.
    pub round: u32,
    /// What the current actor has left.
    pub budget: TurnBudget,
    /// Set once one side is all down.
    pub winner: Option<Side>,
}

impl State {
    /// The actor whose turn it is.
    pub fn current(&self) -> ActorId {
        self.order[self.turn]
    }

    /// Whether another actor already stands on `pos`.
    pub fn occupied(&self, pos: Pos, except: ActorId) -> bool {
        self.actors
            .iter()
            .enumerate()
            .any(|(id, a)| id != except && a.is_up() && a.pos == pos)
    }

    /// The side left standing, if the other is all down.
    pub fn last_side_standing(&self) -> Option<Side> {
        let up = |side| self.actors.iter().any(|a| a.side == side && a.is_up());
        match (up(Side::Party), up(Side::Foes)) {
            (true, false) => Some(Side::Party),
            (false, true) => Some(Side::Foes),
            _ => None,
        }
    }

    /// A 64-bit FNV-1a digest of everything rules depend on, for replay and golden tests.
    pub fn digest(&self) -> u64 {
        let mut h = Fnv::default();
        for a in &self.actors {
            h.write(a.name.as_bytes());
            for n in [a.hp, a.max_hp, a.ac, a.attack_bonus, a.pos.x, a.pos.y] {
                h.write(&n.to_le_bytes());
            }
        }
        // usize is widened to u64 so the digest is the same on every platform.
        let wide = |n: usize| u64::try_from(n).unwrap_or(u64::MAX).to_le_bytes();
        for &id in &self.order {
            h.write(&wide(id));
        }
        h.write(&wide(self.turn));
        h.write(&self.round.to_le_bytes());
        h.write(&self.budget.movement.to_le_bytes());
        h.write(&[u8::from(self.budget.action)]);
        h.0
    }
}

/// FNV-1a; enough for change detection, and dependency-free.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
