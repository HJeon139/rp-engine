//! Sharing one GPU and one memory pool between the language model and the renderer.
//!
//! [`budget`] splits memory once at startup; [`frame`] decides, slice by slice, whether to draw and how many
//! model decode steps to run. Both are plain logic, tested here and tuned by benchmarks on real hardware.

pub mod budget;
pub mod frame;

pub use budget::{Allocation, Request, allocate};
pub use frame::{FramePlanner, Plan, Policy, Scene};
