//! The season the story has reached, and when to hand it to the game.
//!
//! GTA VI (1.0.2.1) picks each in-game day's weather from the active cycle of the active season
//! (winter, spring, summer, autumn; a couple of cycles each, every cycle a list of authored day
//! patterns). The game's scripts choose the season from the story chapter reached (one story flag
//! per chapter), but on this build that choice is not made again when a new chapter starts, so a
//! playthrough stays on the first chapter's winter, which is mostly clear by design. This module
//! decides when to make that same choice, through the same script command the game uses.
//!
//! Pure logic (no game calls), so it is tested on the host.

/// The chapters, latest first: story flag, season and cycle (joaat hashes), and a name.
/// The flag-to-season table is the one the game's own season script uses (found by the PS5
/// VI-Patch "Weather fix" authors in the decrypted script; the hashes are checked against this
/// build's season data at run time).
pub const STORY: [Chapter; 5] = [
    Chapter { flag: 0x9817_5b29, season: AUTUMN, cycle: 0xb0f3_4e0c, number: 5 },
    Chapter { flag: 0x47b0_3a5c, season: SUMMER, cycle: 0xe402_eeea, number: 4 },
    Chapter { flag: 0x35c1_167e, season: SPRING, cycle: 0x6f9d_6d8a, number: 3 },
    Chapter { flag: 0x63f7_f2eb, season: SPRING, cycle: 0x011c_fbc6, number: 2 },
    Chapter { flag: 0x0161_2dbb, season: WINTER, cycle: 0xd74c_17e3, number: 1 },
];

pub const WINTER: u32 = 0x3eac_282a; // joaat("winter")
pub const SPRING: u32 = 0x6a4f_dbc9; // joaat("spring")
pub const SUMMER: u32 = 0x91f6_d955; // joaat("summer")
pub const AUTUMN: u32 = 0x6c51_f409; // joaat("autumn")

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chapter {
    pub flag: u32,
    pub season: u32,
    pub cycle: u32,
    /// 1 to 5.
    pub number: u8,
}

pub fn season_name(hash: u32) -> &'static str {
    match hash {
        WINTER => "Winter",
        SPRING => "Spring",
        SUMMER => "Summer",
        AUTUMN => "Autumn",
        0 => "not loaded",
        _ => "other",
    }
}

/// The furthest chapter whose flag `is_set` says is set.
pub fn chapter(is_set: impl Fn(u32) -> bool) -> Option<Chapter> {
    STORY.iter().copied().find(|c| is_set(c.flag))
}

/// Where a season and cycle stand in the story: the chapter number whose pair it is, 0 for the
/// game's start-up default (winter, any other cycle), `None` for a pair the chapters don't use
/// (a mission's own season, say), which is never replaced.
pub fn story_rank(season: u32, cycle: u32) -> Option<u8> {
    if let Some(c) = STORY.iter().find(|c| c.season == season && c.cycle == cycle) {
        return Some(c.number);
    }
    (season == WINTER).then_some(0)
}

/// One look at the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// The furthest chapter reached (`None` before the first chapter's flag).
    pub chapter: Option<Chapter>,
    /// The game's active season and cycle (0 while its weather data is not loaded).
    pub season: u32,
    pub cycle: u32,
    /// Minutes of the in-game clock that only grow (to see a load or a time skip).
    pub minutes: i64,
    /// A story mission or a cutscene runs: it owns the weather.
    pub busy: bool,
}

/// What the game should be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub chapter: Chapter,
    pub from_season: u32,
    pub from_cycle: u32,
}

/// More in-game minutes than this between two looks: a save was loaded or the time skipped.
pub const JUMP_MINUTES: i64 = 15;

/// Remembers between looks what the game had and what was asked.
#[derive(Debug, Default)]
pub struct Tracker {
    seen: bool,
    last_minutes: i64,
    last_chapter: u8,
    /// A chapter season waits to be applied (first look, a load, a new chapter).
    pending: bool,
    /// Asks the game did not take (it keeps its season): given up after a few.
    misses: u8,
}

pub const MAX_MISSES: u8 = 5;

impl Tracker {
    pub const fn new() -> Self {
        Tracker { seen: false, last_minutes: 0, last_chapter: 0, pending: false, misses: 0 }
    }

    /// Decides from one look whether to ask the game for the chapter's season.
    ///
    /// The season is asked for once per chapter (and again after a load), only forward (a season
    /// already as far as the chapter's or further is kept), never over a season the chapters
    /// don't use (one a mission or activity picked), and never while a mission or cutscene runs.
    pub fn look(&mut self, l: &Look) -> Option<Ask> {
        if l.season == 0 || l.cycle == 0 {
            return None; // weather data not loaded yet
        }
        let number = l.chapter.map_or(0, |c| c.number);
        // A clock jump outside a mission is a load (or a sleep); inside one it is the mission's own
        // time skip, whose season belongs to the mission.
        let jumped =
            self.seen && !l.busy && (l.minutes < self.last_minutes || l.minutes - self.last_minutes > JUMP_MINUTES);
        if !self.seen || jumped || number != self.last_chapter {
            self.pending = true;
            self.misses = 0;
        }
        self.seen = true;
        self.last_minutes = l.minutes;
        self.last_chapter = number;

        if !self.pending {
            return None;
        }
        let Some(ch) = l.chapter else {
            self.pending = false;
            return None;
        };
        let done = match story_rank(l.season, l.cycle) {
            // Already the chapter's, or a later chapter's, or a mission's own: leave it.
            Some(rank) => rank >= ch.number,
            None => true,
        };
        if done {
            self.pending = false;
            return None;
        }
        if l.busy {
            return None; // wait for the mission or cutscene to end
        }
        Some(Ask { chapter: ch, from_season: l.season, from_cycle: l.cycle })
    }

    /// The game's season and cycle read back after an ask.
    pub fn after(&mut self, ask: &Ask, season: u32, cycle: u32) -> bool {
        let took = season == ask.chapter.season && cycle == ask.chapter.cycle;
        if took {
            self.pending = false;
            self.misses = 0;
        } else {
            self.misses += 1;
            if self.misses >= MAX_MISSES {
                self.pending = false;
            }
        }
        took
    }
}

/// Minutes of a date and time that only grow (31-day months are enough for comparing).
pub fn clock_minutes(year: u32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    ((((year as i64) * 12 + month as i64) * 31 + day as i64) * 1440) + hour as i64 * 60 + minute as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINTER_DEFAULT: u32 = 0x1234_5678; // the first winter cycle the game loads with

    fn look(ch: Option<usize>, season: u32, cycle: u32, minutes: i64, busy: bool) -> Look {
        Look { chapter: ch.map(|i| STORY[i]), season, cycle, minutes, busy }
    }

    #[test]
    fn the_furthest_chapter_counts() {
        let set = [0x0161_2dbb, 0x63f7_f2eb, 0x47b0_3a5c];
        assert_eq!(chapter(|f| set.contains(&f)).map(|c| c.number), Some(4));
        assert_eq!(chapter(|_| false), None);
    }

    #[test]
    fn a_later_chapter_moves_the_stuck_winter_on() {
        let mut t = Tracker::new();
        // Chapter 2 (spring) reached, the game still on the first chapter's winter.
        let a = t.look(&look(Some(3), WINTER, 0xd74c_17e3, 100, false)).expect("asks");
        assert_eq!((a.chapter.season, a.chapter.cycle), (SPRING, 0x011c_fbc6));
        assert!(t.after(&a, SPRING, 0x011c_fbc6));
        // Taken: nothing more.
        assert_eq!(t.look(&look(Some(3), SPRING, 0x011c_fbc6, 103, false)), None);
    }

    #[test]
    fn the_start_up_winter_gives_way_to_chapter_one() {
        let mut t = Tracker::new();
        let a = t.look(&look(Some(4), WINTER, WINTER_DEFAULT, 100, false)).expect("asks");
        assert_eq!(a.chapter.number, 1);
    }

    #[test]
    fn a_missions_season_is_kept_until_the_next_chapter() {
        let mut t = Tracker::new();
        assert_eq!(t.look(&look(Some(3), SPRING, 0x011c_fbc6, 100, false)), None);
        // A mission picks summer with a cycle the chapters don't use: kept.
        assert_eq!(t.look(&look(Some(3), SUMMER, 0x968b_63d3, 103, false)), None);
        // A mission picks the first chapter's winter on purpose: kept too (no load, no new chapter).
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 106, false)), None);
        // The next chapter: asked for.
        assert!(t.look(&look(Some(2), WINTER, 0xd74c_17e3, 109, false)).is_some());
    }

    #[test]
    fn never_backwards() {
        let mut t = Tracker::new();
        // Chapter 2 but the game is on chapter 4's summer (a later season): kept.
        assert_eq!(t.look(&look(Some(3), SUMMER, 0xe402_eeea, 100, false)), None);
    }

    #[test]
    fn a_load_asks_again() {
        let mut t = Tracker::new();
        assert_eq!(t.look(&look(Some(3), SPRING, 0x011c_fbc6, 100, false)), None);
        // The save brings back its stuck winter, and the clock jumps.
        assert!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 5000, false)).is_some());
    }

    #[test]
    fn a_missions_time_skip_is_not_a_load() {
        let mut t = Tracker::new();
        assert_eq!(t.look(&look(Some(3), SPRING, 0x011c_fbc6, 100, false)), None);
        // A mission picks the first chapter's winter and skips six hours.
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 103, true)), None);
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 463, true)), None);
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 466, false)), None);
    }

    #[test]
    fn missions_and_cutscenes_are_waited_for() {
        let mut t = Tracker::new();
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 100, true)), None);
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 103, true)), None);
        assert!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 106, false)).is_some());
    }

    #[test]
    fn nothing_before_the_story_or_the_weather_data() {
        let mut t = Tracker::new();
        assert_eq!(t.look(&look(None, WINTER, WINTER_DEFAULT, 100, false)), None);
        assert_eq!(t.look(&look(Some(0), 0, 0, 103, false)), None);
    }

    #[test]
    fn a_refused_ask_is_retried_a_few_times() {
        let mut t = Tracker::new();
        for i in 0..MAX_MISSES {
            let a = t.look(&look(Some(3), WINTER, 0xd74c_17e3, 100 + i as i64, false)).expect("asks");
            assert!(!t.after(&a, WINTER, 0xd74c_17e3));
        }
        assert_eq!(t.look(&look(Some(3), WINTER, 0xd74c_17e3, 106, false)), None);
    }

    #[test]
    fn the_table_goes_forward() {
        for w in STORY.windows(2) {
            assert!(w[0].number > w[1].number);
        }
        assert_eq!(story_rank(WINTER, 0xd74c_17e3), Some(1));
        assert_eq!(story_rank(WINTER, WINTER_DEFAULT), Some(0));
        assert_eq!(story_rank(SUMMER, 0x968b_63d3), None);
    }
}
