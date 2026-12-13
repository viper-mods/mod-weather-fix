//! Weather Fix (`viper_weather_fix`): lets GTA VI's own weather system run on 1.0.2.1.
//!
//! The game picks every in-game day's weather from the active cycle of the active season (winter,
//! spring, summer, autumn), each cycle a list of day patterns Rockstar authored. Its scripts choose
//! the season from the story chapter reached, but on 1.0.2.1 that choice is never made again when a
//! new chapter starts, so a playthrough stays on the first chapter's winter (mostly clear skies by
//! design) and its saves keep it. The game's own 1.0.2.2 notes: "Fixed an issue that resulted in
//! the weather not changing for extended periods".
//!
//! This mod makes the missing choice: every few seconds it reads the story flags and the active
//! season through the game's own script commands, and when the chapter reached has a later season
//! than the game is on, it asks the game for that season through the same command its scripts use
//! (once per chapter, again after a load, only forward, never over a season a mission picked, never
//! during a mission or cutscene). Which weather each day gets, how it blends, where it rains: all the
//! game's own.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

mod season;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use core::cell::RefCell;

use season::{Ask, Look, Tracker};
use viper::commands::Args;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Flow, Game, Mod, Result, TaskId};

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The game's script commands used (handlers checked in this build's code).
mod cmd {
    /// `(u32 story flag) -> bool`: read-only lookup in the active story-flag table.
    /// (Note: `0x622C_67FF_3C2B_DB16` removes script/save-loaded flags on match.)
    pub const IS_STORY_FLAG_SET: u64 = 0xD0D3_FDB7_0A5F_EE95;
    /// `() -> u32`: the active season's name hash.
    pub const GET_SEASON: u64 = 0xA8DE_A124_30B4_DBDA;
    /// `() -> u32`: the active cycle's name hash.
    pub const GET_SEASON_CYCLE: u64 = 0x3F3A_CBCC_0677_FAF4;
    /// `(u32 season, u32 cycle)`: the command the game's scripts set the season with.
    pub const SET_SEASON_AND_CYCLE: u64 = 0xA1AF_F1EB_FAAD_1345;
}

/// The story-mission controller script: loaded while a story mission runs.
const MISSION_CONTROLLER: u32 = 0xB63F_E7D7;
const LOOK_MS: u64 = 3_000;
const PAGE_MAIN: u32 = 0;
const ROW_ENABLED: usize = 0;
const STORE_ENABLED: &str = "story_season";

struct State {
    enabled: bool,
    tracker: Tracker,
    task: Option<TaskId>,
    last: Look,
    status: String,
}

impl State {
    fn new() -> Self {
        State { enabled: true, tracker: Tracker::new(), task: None, last: Look::default(), status: String::from("waiting for the game") }
    }
}

fn call_u32(g: &Game<'_>, hash: u64, args: &Args) -> Option<u32> {
    // SAFETY: each command above takes exactly the arguments built for it and writes one slot.
    unsafe { g.call_by_hash(hash, args, 1) }.map(|r| r.u32())
}

fn flag_set(g: &Game<'_>, flag: u32) -> bool {
    let mut a = Args::new();
    a.u32(flag);
    // SAFETY: (u32) -> bool.
    unsafe { g.call_by_hash(cmd::IS_STORY_FLAG_SET, &a, 1) }.is_some_and(|r| r.bool())
}

fn read_season(g: &Game<'_>) -> (u32, u32) {
    let none = Args::new();
    (call_u32(g, cmd::GET_SEASON, &none).unwrap_or(0), call_u32(g, cmd::GET_SEASON_CYCLE, &none).unwrap_or(0))
}

fn look(g: &Game<'_>) -> Look {
    let (season, cycle) = read_season(g);
    #[cfg(feature = "diag")]
    if let Some(n) = g.store().get("diag_chapter").and_then(|v| v.trim().parse::<u8>().ok()) {
        let d = g.date();
        let (h, m, _) = g.clock_time();
        return Look {
            chapter: season::STORY.iter().copied().find(|c| c.number == n),
            season,
            cycle,
            minutes: season::clock_minutes(d.year, d.month, d.day, h, m),
            busy: g.script(MISSION_CONTROLLER).is_some() || g.cutscene_active(),
        };
    }
    let d = g.date();
    let (h, m, _) = g.clock_time();
    Look {
        chapter: season::detect_chapter(|f| flag_set(g, f), season, cycle),
        season,
        cycle,
        minutes: season::clock_minutes(d.year, d.month, d.day, h, m),
        busy: g.script(MISSION_CONTROLLER).is_some() || g.cutscene_active(),
    }
}

fn apply(g: &Game<'_>, ask: &Ask) {
    let mut a = Args::new();
    a.u32(ask.chapter.season).u32(ask.chapter.cycle);
    // SAFETY: (u32 season, u32 cycle) -> nothing.
    unsafe { g.call_by_hash(cmd::SET_SEASON_AND_CYCLE, &a, 0) };
}

#[cfg(feature = "diag")]
fn diag(g: &Game<'_>, l: &Look) {
    let ws = g.weather_state();
    let types = g.weather_types();
    let idx = |h: u32| types.iter().position(|t| t.0 == h).map_or(-1, |i| i as i32);
    let d = g.date();
    let (h, m, _) = g.clock_time();
    let flags: [u8; 5] = [
        flag_set(g, season::STORY[4].flag) as u8,
        flag_set(g, season::STORY[3].flag) as u8,
        flag_set(g, season::STORY[2].flag) as u8,
        flag_set(g, season::STORY[1].flag) as u8,
        flag_set(g, season::STORY[0].flag) as u8,
    ];
    viper::log!(
        "diag {}-{:02}-{:02} {:02}:{:02} ch={} flags={:?} season={}({:#010x}/{:#010x}) weather {}({:#010x}) -> {}({:#010x}) {:.2} busy={}",
        d.year, d.month, d.day, h, m, l.chapter.map_or(0, |c| c.number), flags,
        season::season_name(l.season), l.season, l.cycle,
        idx(ws.from), ws.from, idx(ws.to), ws.to, ws.blend, l.busy
    );
}

fn tick(st: &mut State, g: &Game<'_>) {
    let l = look(g);
    #[cfg(feature = "diag")]
    {
        diag(g, &l);
        if let Some(ms) = g.store().get("diag_minute_ms").and_then(|v| v.trim().parse::<u32>().ok()) {
            let _ = g.set_minute_length(ms);
        }
    }
    st.last = l;
    if !st.enabled {
        return;
    }
    let Some(ask) = st.tracker.look(&l) else { return };
    apply(g, &ask);
    let (season, cycle) = read_season(g);
    let took = st.tracker.after(&ask, season, cycle);
    let d = g.date();
    let (h, m, _) = g.clock_time();
    let when = format!("{}-{:02}-{:02} {:02}:{:02}", d.year, d.month, d.day, h, m);
    if took {
        st.status = format!("{} set for chapter {} ({when})", season::season_name(season), ask.chapter.number);
        st.last.season = season;
        st.last.cycle = cycle;
    }
    viper::log!(
        "weather-fix: chapter {} reached, season {} ({:#010x}/{:#010x}) -> {} ({:#010x}/{:#010x}) at {when}: {}",
        ask.chapter.number,
        season::season_name(ask.from_season),
        ask.from_season,
        ask.from_cycle,
        season::season_name(ask.chapter.season),
        ask.chapter.season,
        ask.chapter.cycle,
        if took { "taken" } else { "not taken, will retry" }
    );
}

struct WeatherMenu {
    st: Rc<RefCell<State>>,
}

impl WeatherMenu {
    fn page(&self, g: &Game<'_>) -> Page {
        let st = self.st.borrow();
        let l = st.last;
        let ws = g.weather_state();
        let rows = vec![
            Row::toggle("Story seasons", st.enabled).description(
                "Lets the game move to the season of the story chapter you reached, as Rockstar intended. Off: the game's own (stuck) season stays.",
            ),
            Row::action("Chapter reached")
                .detail(l.chapter.map_or(String::from("none yet"), |c| format!("{}", c.number))),
            Row::action("Season").detail(String::from(season::season_name(l.season))).description(format!(
                "The game's active season and cycle ({:#010x} / {:#010x}). Each day's weather comes from it.",
                l.season, l.cycle
            )),
            Row::action("Weather now").detail(format!("{:#010x} -> {:#010x} ({:.0}%)", ws.from, ws.to, ws.blend * 100.0)),
            Row::action("Last change").detail(st.status.clone()),
        ];
        Page::new(PAGE_MAIN, format!("Weather Fix v{MOD_VERSION}"), rows)
    }
}

impl MenuHandler for WeatherMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        tick(&mut self.st.borrow_mut(), g);
        Ok(self.page(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        if let Event::Selected { page: PAGE_MAIN, row: ROW_ENABLED } = event {
            let on = {
                let mut st = self.st.borrow_mut();
                st.enabled = !st.enabled;
                st.tracker = Tracker::new();
                st.enabled
            };
            let _ = g.store().set(STORE_ENABLED, if on { "1" } else { "0" });
            viper::log!("weather-fix: story seasons {}", if on { "on" } else { "off" });
        }
        self.tick(g, menu);
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let page = self.page(g);
        if let Some(cur) = menu.page_mut() {
            cur.set_rows(page.rows);
        }
    }
}

fn register(m: &mut Mod) {
    m.author("VIper Community");
    m.description(
        "Lets GTA VI's own weather run on 1.0.2.1: the game moves to the season of the story chapter you reached, as Rockstar designed it.",
    );
    let st = Rc::new(RefCell::new(State::new()));
    m.mod_menu(WeatherMenu { st: Rc::clone(&st) });
    {
        let st = Rc::clone(&st);
        m.on_start(move |g| {
            let mut s = st.borrow_mut();
            s.enabled = g.store().get(STORE_ENABLED).map_or(true, |v| v.trim() != "0");
            s.tracker = Tracker::new();
            if let Some(old) = s.task.take() {
                g.cancel(old);
            }
            let st_tick = Rc::clone(&st);
            s.task = Some(g.every(LOOK_MS, move |g| {
                tick(&mut st_tick.borrow_mut(), g);
                Ok(Flow::Continue)
            }));
            tick(&mut s, g);
            let l = s.last;
            viper::log!(
                "weather-fix v{MOD_VERSION}: ready (story seasons {}); chapter {}, season {} ({:#010x}/{:#010x})",
                if s.enabled { "on" } else { "off" },
                l.chapter.map_or(0, |c| c.number),
                season::season_name(l.season),
                l.season,
                l.cycle
            );
            Ok(())
        });
    }
    {
        let st = Rc::clone(&st);
        m.on_unload(move |g| {
            if let Some(t) = st.borrow_mut().task.take() {
                g.cancel(t);
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::cmd;

    #[test]
    fn story_flag_query_uses_read_only_native() {
        // 0xD0D3_FDB7_0A5F_EE95 is the read-only lookup; 0x622C_67FF_3C2B_DB16 removes flags on match.
        assert_eq!(cmd::IS_STORY_FLAG_SET, 0xD0D3_FDB7_0A5F_EE95);
        assert_ne!(cmd::IS_STORY_FLAG_SET, 0x622C_67FF_3C2B_DB16);
    }
}
