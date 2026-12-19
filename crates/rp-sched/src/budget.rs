//! One memory budget for the model and the renderer, sized once at startup.
//!
//! On Apple silicon the GPU and CPU share memory, so the model's weights, its KV cache and the renderer's
//! textures all draw on the same pool. The rule here: fixed costs first, then every pool's floor, then the KV
//! cache up to what it wants, and only then textures. Texture quality drops before the model loses context.

use std::fmt;

/// Bytes, as a plain integer.
pub type Bytes = u64;

/// What each part asks for. Floors must fit; wants are filled in priority order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// Model weights; fixed once the model is chosen.
    pub weights: Bytes,
    /// KV cache needed for the shortest usable context.
    pub kv_min: Bytes,
    /// KV cache for the full context we would like.
    pub kv_want: Bytes,
    /// Textures at the lowest quality we ship.
    pub textures_min: Bytes,
    /// Textures at full quality.
    pub textures_want: Bytes,
    /// Meshes, audio, the game itself and headroom for the OS.
    pub other: Bytes,
}

/// What each part gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allocation {
    /// Model weights.
    pub weights: Bytes,
    /// KV cache.
    pub kv: Bytes,
    /// Texture pool.
    pub textures: Bytes,
    /// Everything else.
    pub other: Bytes,
}

impl Allocation {
    /// Bytes handed out in total.
    pub fn total(&self) -> Bytes {
        self.weights + self.kv + self.textures + self.other
    }
}

/// The floors alone do not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverBudget {
    /// Bytes the floors need.
    pub needed: Bytes,
    /// Bytes available.
    pub available: Bytes,
}

impl fmt::Display for OverBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the minimum needs {} bytes but only {} are available",
            self.needed, self.available
        )
    }
}

impl std::error::Error for OverBudget {}

/// Split `available` bytes across the request: floors first, then the KV cache, then textures.
///
/// # Errors
/// [`OverBudget`] when the weights, `other` and both floors do not fit.
pub fn allocate(available: Bytes, req: Request) -> Result<Allocation, OverBudget> {
    let kv_want = req.kv_want.max(req.kv_min);
    let textures_want = req.textures_want.max(req.textures_min);
    let floors = [req.weights, req.other, req.kv_min, req.textures_min]
        .iter()
        .fold(0u64, |a, &b| a.saturating_add(b));
    if floors > available {
        return Err(OverBudget {
            needed: floors,
            available,
        });
    }
    let mut spare = available - floors;
    let kv_extra = (kv_want - req.kv_min).min(spare);
    spare -= kv_extra;
    let tex_extra = (textures_want - req.textures_min).min(spare);
    Ok(Allocation {
        weights: req.weights,
        kv: req.kv_min + kv_extra,
        textures: req.textures_min + tex_extra,
        other: req.other,
    })
}

/// KV-cache bytes for a context: two tensors (keys and values) per layer, per KV head, per token.
pub fn kv_bytes(
    layers: u64,
    kv_heads: u64,
    head_dim: u64,
    bytes_per_value: u64,
    tokens: u64,
) -> Bytes {
    2 * layers * kv_heads * head_dim * bytes_per_value * tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: Bytes = 1 << 30;

    fn request() -> Request {
        Request {
            weights: 5 * GB,
            kv_min: GB,
            kv_want: 3 * GB,
            textures_min: GB,
            textures_want: 4 * GB,
            other: 2 * GB,
        }
    }

    #[test]
    fn plenty_of_memory_fills_every_want() {
        let a = allocate(32 * GB, request()).unwrap();
        assert_eq!((a.kv, a.textures), (3 * GB, 4 * GB));
    }

    #[test]
    fn textures_shrink_before_the_kv_cache() {
        // 9 GB of floors, 11 GB available: the KV cache takes its 2 GB extra, textures get nothing extra.
        let a = allocate(11 * GB, request()).unwrap();
        assert_eq!((a.kv, a.textures), (3 * GB, GB));
        assert_eq!(a.total(), 11 * GB);
    }

    #[test]
    fn floors_that_do_not_fit_are_an_error() {
        let err = allocate(8 * GB, request()).unwrap_err();
        assert_eq!(
            err,
            OverBudget {
                needed: 9 * GB,
                available: 8 * GB
            }
        );
    }

    #[test]
    fn kv_size_for_a_known_shape() {
        // 32 layers, 8 KV heads of 128 dims, fp16, 8k tokens: 1 GiB.
        assert_eq!(kv_bytes(32, 8, 128, 2, 8192), GB);
    }
}
