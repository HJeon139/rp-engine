//! Seeded randomness. Every die in the game comes from here, so a seed and a command log replay a game exactly.

/// xoshiro256** seeded through splitmix64: small, fast and good enough for dice; not for cryptography.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// A generator whose whole sequence is fixed by `seed`.
    pub fn new(seed: u64) -> Self {
        // splitmix64 spreads a small seed over the 256-bit state, which must never be all zero.
        let mut x = seed;
        let mut next = || {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        Self {
            s: [next(), next(), next(), next()],
        }
    }

    /// The next raw 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// A uniform value in `1..=sides`, without modulo bias (Lemire's multiply-and-reject).
    ///
    /// # Panics
    /// If `sides` is zero.
    pub fn roll(&mut self, sides: u32) -> u32 {
        assert!(sides > 0, "a die needs at least one side");
        let range = u64::from(sides);
        let threshold = range.wrapping_neg() % range;
        loop {
            let m = u128::from(self.next_u64()) * u128::from(range);
            // The low 64 bits decide rejection; the high bits are the value. Truncation is the intent.
            #[allow(clippy::cast_possible_truncation)]
            let low = m as u64;
            if low >= threshold {
                let value = u32::try_from(m >> 64).expect("value is below sides");
                return value + 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn rolls_stay_in_range_and_cover_every_face() {
        let mut rng = Rng::new(7);
        let mut seen = [0u32; 20];
        for _ in 0..20_000 {
            let r = rng.roll(20);
            assert!((1..=20).contains(&r));
            seen[(r - 1) as usize] += 1;
        }
        // Each face expects 1,000; a fair die stays well inside these bounds.
        assert!(seen.iter().all(|&n| (850..1150).contains(&n)), "{seen:?}");
    }
}
