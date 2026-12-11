//! Level curve: reaching level `L` takes `50 * L * (L - 1)` XP in total,
//! so each level costs 100 XP more than the one before it
//! (level 2 at 100, level 3 at 300, level 5 at 1 000, level 10 at 4 500).

use serde::Serialize;

pub const STEP: i64 = 50;

/// Total XP needed to reach `level` (level 1 needs nothing).
pub fn xp_for_level(level: u32) -> i64 {
    let l = level.max(1) as i64;
    STEP * l * (l - 1)
}

pub fn level_for_xp(xp: i64) -> u32 {
    let mut level = 1u32;
    while xp >= xp_for_level(level + 1) {
        level += 1;
    }
    level
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelInfo {
    pub level: u32,
    pub xp: i64,
    /// Total XP at which the current level started.
    pub level_start_xp: i64,
    /// Total XP at which the next level starts.
    pub next_level_xp: i64,
    pub xp_into_level: i64,
    pub xp_to_next: i64,
}

pub fn info(xp: i64) -> LevelInfo {
    let xp = xp.max(0);
    let level = level_for_xp(xp);
    let start = xp_for_level(level);
    let next = xp_for_level(level + 1);
    LevelInfo {
        level,
        xp,
        level_start_xp: start,
        next_level_xp: next,
        xp_into_level: xp - start,
        xp_to_next: next - xp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(99), 1);
        assert_eq!(level_for_xp(100), 2);
        assert_eq!(level_for_xp(299), 2);
        assert_eq!(level_for_xp(300), 3);
        assert_eq!(level_for_xp(1_000), 5);
        assert_eq!(level_for_xp(4_500), 10);
        assert_eq!(level_for_xp(-5), 1);
        let i = info(350);
        assert_eq!((i.level, i.level_start_xp, i.next_level_xp), (3, 300, 600));
        assert_eq!((i.xp_into_level, i.xp_to_next), (50, 250));
    }
}
