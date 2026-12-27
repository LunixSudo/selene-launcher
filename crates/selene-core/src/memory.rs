use std::path::Path;

use crate::{Result, mods};

pub const MIN_MB: u64 = 1024;
const SYSTEM_RESERVE_MB: u64 = 2048;

pub async fn for_game(game_dir: &Path, total_mb: u64) -> Result<u32> {
    Ok(recommended_mb(
        total_mb,
        mods::enabled_count(game_dir).await?,
    ))
}

/// Memory to allocate when the player hasn't set a limit.
///
/// Start with 3 GB for recent vanilla versions and allow more for larger packs. Cap the game at
/// half the installed RAM and leave at least 2 GB for the OS to avoid swapping. Use nominal
/// capacity for the half-RAM limit because Windows reports less when the GPU reserves memory.
pub fn recommended_mb(total_mb: u64, mod_count: usize) -> u32 {
    let wanted: u64 = match mod_count {
        0 => 3072,
        1..=50 => 5120,
        51..=150 => 8192,
        _ => 10_240,
    };
    let installed_mb = total_mb.div_ceil(1024) * 1024;
    let ceiling = (installed_mb / 2)
        .min(total_mb.saturating_sub(SYSTEM_RESERVE_MB))
        .max(MIN_MB);
    u32::try_from(wanted.min(ceiling).max(MIN_MB)).unwrap_or(u32::MAX)
}

/// Maximum the player can select while leaving enough memory for the OS.
pub fn max_mb(total_mb: u64) -> u32 {
    u32::try_from(total_mb.saturating_sub(SYSTEM_RESERVE_MB).max(MIN_MB)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_with_mods() {
        assert_eq!(recommended_mb(32_768, 0), 3072);
        assert_eq!(recommended_mb(32_768, 20), 5120);
        assert_eq!(recommended_mb(32_768, 100), 8192);
        assert_eq!(recommended_mb(32_768, 300), 10_240);
    }

    #[test]
    fn leaves_the_system_enough() {
        assert_eq!(recommended_mb(65_536, 300), 10_240);
        assert_eq!(recommended_mb(16_384, 300), 8192);
        assert_eq!(recommended_mb(12_288, 100), 6144);
        assert_eq!(recommended_mb(8192, 300), 4096);
        assert_eq!(recommended_mb(7900, 300), 4096);
        assert_eq!(recommended_mb(4096, 20), 2048);
        assert_eq!(recommended_mb(1024, 0), 1024);
    }

    #[test]
    fn leaves_room_for_the_system() {
        assert_eq!(max_mb(16_384), 14_336);
        assert_eq!(max_mb(2048), 1024);
    }
}
