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

/// The story chapter that owns `(season, cycle)`, if any.
pub fn chapter_from_season(season: u32, cycle: u32) -> Option<Chapter> {
    STORY.iter().copied().find(|c| c.season == season && c.cycle == cycle)
}

/// Detects the chapter reached: prefers the furthest active story flag, and falls back to an exact
/// `(season, cycle)` match in [`STORY`] if no flags are set (for example, a save previously written
/// after v0.2.0 cleared the chapter flags while already on a chapter's season/cycle).
///
/// Returns `None` before chapter 1 (startup default winter uses a cycle not in [`STORY`]) and for
/// non-story cycles when no story flag is set.
pub fn detect_chapter(is_set: impl Fn(u32) -> bool, season: u32, cycle: u32) -> Option<Chapter> {
    chapter(is_set).or_else(|| chapter_from_season(season, cycle))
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
            // Weather data unloaded (boot or mid-session save reload): treat the next loaded look
            // as fresh so a reload into the same chapter at a similar clock time still re-checks.
            self.seen = false;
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

    #[test]
    fn detects_every_chapter_cumulative_and_single_flag() {
        // Chapters 1..=5 in STORY are stored latest-first (index 4 is ch 1, index 0 is ch 5).
        for ch_num in 1u8..=5 {
            let expected = STORY.iter().copied().find(|c| c.number == ch_num).unwrap();
            // Only this chapter's flag set.
            assert_eq!(
                detect_chapter(|f| f == expected.flag, WINTER, WINTER_DEFAULT),
                Some(expected),
                "single flag for chapter {ch_num}"
            );
            // All flags 1..=ch_num set cumulatively, game stuck on chapter 1 winter.
            let cum_flags: [u32; 5] = [
                STORY[4].flag,
                STORY[3].flag,
                STORY[2].flag,
                STORY[1].flag,
                STORY[0].flag,
            ];
            let active = &cum_flags[..ch_num as usize];
            assert_eq!(
                detect_chapter(|f| active.contains(&f), WINTER, 0xd74c_17e3),
                Some(expected),
                "cumulative flags 1..={ch_num}"
            );
        }
    }

    #[test]
    fn fallback_from_season_cycle_when_flags_missing() {
        // No flags set + startup default winter -> None (pre-chapter 1 / prologue).
        assert_eq!(detect_chapter(|_| false, WINTER, 0xb0dc_b669), None);
        assert_eq!(detect_chapter(|_| false, WINTER, WINTER_DEFAULT), None);
        // No flags set + unloaded weather -> None.
        assert_eq!(detect_chapter(|_| false, 0, 0), None);
        // No flags set + mission-only cycle -> None (must not falsely claim a chapter).
        assert_eq!(detect_chapter(|_| false, SUMMER, 0x968b_63d3), None);
        // No flags set + exact chapter (season, cycle) pair -> recovers that chapter cleanly.
        for c in STORY {
            assert_eq!(detect_chapter(|_| false, c.season, c.cycle), Some(c));
            // And Tracker must not re-ask when already on that chapter's season/cycle.
            let mut t = Tracker::new();
            assert_eq!(t.look(&Look { chapter: Some(c), season: c.season, cycle: c.cycle, minutes: 100, busy: false }), None);
        }
        // Story flag always overrides active season/cycle (e.g. ch 3 flag while on ch 1 winter or mission summer).
        let ch3 = STORY[2];
        assert_eq!(detect_chapter(|f| f == ch3.flag, WINTER, 0xd74c_17e3), Some(ch3));
        assert_eq!(detect_chapter(|f| f == ch3.flag, SUMMER, 0x968b_63d3), Some(ch3));
    }

    #[test]
    fn startup_boot_then_chapter_three_save_load_applies_spring() {
        let mut t = Tracker::new();
        // 1. Loading screen before save restores: no flags, startup default winter.
        let boot = Look {
            chapter: detect_chapter(|_| false, WINTER, 0xb0dc_b669),
            season: WINTER,
            cycle: 0xb0dc_b669,
            minutes: 100,
            busy: false,
        };
        assert_eq!(boot.chapter, None);
        assert_eq!(t.look(&boot), None);

        // 2. Chapter 3 save finishes loading while intro/load script has busy=true; stuck on ch 1 winter.
        let ch3_flags = [STORY[4].flag, STORY[3].flag, STORY[2].flag];
        let loading_world = Look {
            chapter: detect_chapter(|f| ch3_flags.contains(&f), WINTER, 0xd74c_17e3),
            season: WINTER,
            cycle: 0xd74c_17e3,
            minutes: 500,
            busy: true,
        };
        assert_eq!(loading_world.chapter.map(|c| c.number), Some(3));
        assert_eq!(t.look(&loading_world), None);

        // 3. Multiple ticks while busy=true: chapter stays 3, waits for busy=false.
        assert_eq!(t.look(&Look { minutes: 501, ..loading_world }), None);

        // 4. Control handed to player (busy=false): immediately asks for chapter 3 Spring.
        let ready = Look { minutes: 502, busy: false, ..loading_world };
        let ask = t.look(&ready).expect("should apply chapter 3 spring");
        assert_eq!(ask.chapter.number, 3);
        assert_eq!((ask.chapter.season, ask.chapter.cycle), (SPRING, 0x6f9d_6d8a));
        assert!(t.after(&ask, SPRING, 0x6f9d_6d8a));

        // 5. Subsequent ticks stay on chapter 3 with no redundant asks.
        for m in 503..510 {
            assert_eq!(
                t.look(&Look {
                    chapter: detect_chapter(|f| ch3_flags.contains(&f), SPRING, 0x6f9d_6d8a),
                    season: SPRING,
                    cycle: 0x6f9d_6d8a,
                    minutes: m,
                    busy: false,
                }),
                None
            );
        }
    }

    #[test]
    fn manual_save_reload_across_chapters_and_same_chapter_via_unload() {
        let mut t = Tracker::new();
        // Start in Chapter 3 with Spring already applied.
        assert_eq!(t.look(&look(Some(2), SPRING, 0x6f9d_6d8a, 1000, false)), None);

        // Manual load of a Chapter 4 save (stuck on ch 1 winter) -> immediately applies Summer.
        let ask4 = t.look(&look(Some(1), WINTER, 0xd74c_17e3, 1002, false)).expect("ch4 summer");
        assert_eq!(ask4.chapter.number, 4);
        assert_eq!((ask4.chapter.season, ask4.chapter.cycle), (SUMMER, 0xe402_eeea));
        assert!(t.after(&ask4, SUMMER, 0xe402_eeea));

        // Manual load of an earlier Chapter 2 save (stuck on ch 1 winter) -> chapter changed (4 -> 2), applies ch2 Spring.
        let ask2 = t.look(&look(Some(3), WINTER, 0xd74c_17e3, 1004, false)).expect("ch2 spring");
        assert_eq!(ask2.chapter.number, 2);
        assert_eq!((ask2.chapter.season, ask2.chapter.cycle), (SPRING, 0x011c_fbc6));
        assert!(t.after(&ask2, SPRING, 0x011c_fbc6));

        // Manual reload of the SAME Chapter 2 save at a nearby clock time (+4 min, <= JUMP_MINUTES),
        // going through a loading screen where weather data momentarily unloads (0, 0).
        assert_eq!(t.look(&look(None, 0, 0, 1005, false)), None);
        let ask2_again = t.look(&look(Some(3), WINTER, 0xd74c_17e3, 1008, false)).expect("re-asks after unload");
        assert_eq!(ask2_again.chapter.number, 2);
        assert!(t.after(&ask2_again, SPRING, 0x011c_fbc6));

        // Manual load of a Chapter 5 / endgame save (stuck on ch 1 winter) -> applies Autumn.
        let ask5 = t.look(&look(Some(0), WINTER, 0xd74c_17e3, 1010, false)).expect("ch5 autumn");
        assert_eq!(ask5.chapter.number, 5);
        assert_eq!((ask5.chapter.season, ask5.chapter.cycle), (AUTUMN, 0xb0f3_4e0c));
        assert!(t.after(&ask5, AUTUMN, 0xb0f3_4e0c));
    }
}
