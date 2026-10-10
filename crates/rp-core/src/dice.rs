//! Dice expressions and rolls. Every face is kept so the UI can show the dice, as BG3 does.

use crate::rng::Rng;
use std::fmt;
use std::str::FromStr;

/// A dice expression such as `2d6+3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice {
    /// How many dice.
    pub count: u32,
    /// Faces per die.
    pub sides: u32,
    /// Flat bonus or penalty added to the sum.
    pub modifier: i32,
}

/// One roll of a [`Dice`] expression, with every face shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollResult {
    /// The expression that was rolled.
    pub dice: Dice,
    /// Each die's face, in roll order.
    pub faces: Vec<u32>,
    /// Sum of the faces plus the modifier.
    pub total: i32,
}

/// Whether a d20 test rolls one die, or two and keeps the higher or lower.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Advantage {
    /// One d20.
    #[default]
    Normal,
    /// Two d20, keep the higher.
    Advantage,
    /// Two d20, keep the lower.
    Disadvantage,
}

/// A d20 test: the faces rolled, the one kept, and the total with the bonus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct D20Roll {
    /// One face, or two under advantage or disadvantage.
    pub faces: Vec<u32>,
    /// The face that counts.
    pub kept: u32,
    /// `kept` plus the bonus.
    pub total: i32,
}

impl D20Roll {
    /// A natural 20.
    pub fn is_critical(&self) -> bool {
        self.kept == 20
    }

    /// A natural 1.
    pub fn is_fumble(&self) -> bool {
        self.kept == 1
    }
}

impl Dice {
    /// `count`d`sides`+`modifier`.
    pub const fn new(count: u32, sides: u32, modifier: i32) -> Self {
        Self {
            count,
            sides,
            modifier,
        }
    }

    /// Roll every die and sum them with the modifier.
    pub fn roll(self, rng: &mut Rng) -> RollResult {
        let faces: Vec<u32> = (0..self.count).map(|_| rng.roll(self.sides)).collect();
        let sum: i64 = faces.iter().map(|&f| i64::from(f)).sum();
        let total = i32::try_from(sum + i64::from(self.modifier)).unwrap_or(i32::MAX);
        RollResult {
            dice: self,
            faces,
            total,
        }
    }
}

/// Roll a d20 test with a flat bonus.
pub fn d20(rng: &mut Rng, bonus: i32, advantage: Advantage) -> D20Roll {
    let first = rng.roll(20);
    let (faces, kept) = match advantage {
        Advantage::Normal => (vec![first], first),
        Advantage::Advantage => {
            let second = rng.roll(20);
            (vec![first, second], first.max(second))
        }
        Advantage::Disadvantage => {
            let second = rng.roll(20);
            (vec![first, second], first.min(second))
        }
    };
    let total = i32::try_from(kept).unwrap_or(20) + bonus;
    D20Roll { faces, kept, total }
}

impl fmt::Display for Dice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}d{}", self.count, self.sides)?;
        match self.modifier {
            0 => Ok(()),
            m if m > 0 => write!(f, "+{m}"),
            m => write!(f, "{m}"),
        }
    }
}

/// Why a dice expression did not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseDiceError(String);

impl fmt::Display for ParseDiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a dice expression: {}", self.0)
    }
}

impl std::error::Error for ParseDiceError {}

impl FromStr for Dice {
    type Err = ParseDiceError;

    /// Parses `NdS`, `NdS+M`, `NdS-M` and `dS` (one die).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseDiceError(s.to_owned());
        let text: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let (count, rest) = text.split_once('d').ok_or_else(err)?;
        let count = if count.is_empty() {
            1
        } else {
            count.parse().map_err(|_| err())?
        };
        let split = rest.find(['+', '-']).unwrap_or(rest.len());
        let (sides, modifier) = rest.split_at(split);
        let sides: u32 = sides.parse().map_err(|_| err())?;
        let modifier = if modifier.is_empty() {
            0
        } else {
            modifier.parse().map_err(|_| err())?
        };
        if count == 0 || sides == 0 {
            return Err(err());
        }
        Ok(Self {
            count,
            sides,
            modifier,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints_expressions() {
        for (text, dice) in [
            ("2d6+3", Dice::new(2, 6, 3)),
            ("d20", Dice::new(1, 20, 0)),
            ("1d8-1", Dice::new(1, 8, -1)),
        ] {
            let parsed: Dice = text.parse().unwrap();
            assert_eq!(parsed, dice);
            assert_eq!(
                parsed.to_string(),
                if text == "d20" { "1d20" } else { text }
            );
        }
        for bad in ["", "2x6", "0d6", "2d0", "2d6+", "dd6"] {
            assert!(bad.parse::<Dice>().is_err(), "{bad}");
        }
    }

    #[test]
    fn roll_total_is_faces_plus_modifier() {
        let mut rng = Rng::new(1);
        let r = Dice::new(3, 6, 2).roll(&mut rng);
        assert_eq!(r.faces.len(), 3);
        let sum: u32 = r.faces.iter().sum();
        assert_eq!(r.total, i32::try_from(sum).unwrap() + 2);
    }

    #[test]
    fn advantage_keeps_the_higher_face() {
        let mut rng = Rng::new(9);
        for _ in 0..200 {
            let adv = d20(&mut rng, 0, Advantage::Advantage);
            assert_eq!(adv.kept, *adv.faces.iter().max().unwrap());
            let dis = d20(&mut rng, 0, Advantage::Disadvantage);
            assert_eq!(dis.kept, *dis.faces.iter().min().unwrap());
        }
    }
}
