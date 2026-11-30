//! 録音と効果音（Kotlin の `javax.sound` の代わり）。`resample` は常に使え、`mic`・`player` は feature `device`

pub mod resample;

#[cfg(feature = "device")]
pub mod mic;
#[cfg(feature = "device")]
pub mod player;
