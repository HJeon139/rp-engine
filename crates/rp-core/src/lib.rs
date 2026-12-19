//! The lean core of the role-playing engine: rules, seeded dice and the authority over game state.
//!
//! It runs headless with no dependencies. A renderer and the language model sit outside it: they send
//! [`Command`]s and receive [`Event`]s. Models never roll dice; every die comes from the engine's seeded [`Rng`].

pub mod dice;
pub mod engine;
pub mod rng;
pub mod state;

pub use dice::{Advantage, Dice};
pub use engine::{Command, Engine, Event, Rejection};
pub use rng::Rng;
pub use state::{Actor, ActorId, Pos, Side, State};
