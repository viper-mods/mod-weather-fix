# Changelog

## v0.2.1

- **Fixed: "Chapter reached" showing "none yet" on loaded saves.** v0.2.0 queried chapter progress
  through script command `0x622C67FF3C2BDB16`, which is actually a destructive flag-removal command
  (it deletes script- and save-loaded flags from the active story-flag table on the first match).
  The mod now uses the read-only lookup command `0xD0D3FDB70A5FEE95`, so chapter flags stay intact
  across every check and save reload.
- **Immediate refresh on menu open and save reloads:** opening the Weather Fix menu now polls the
  current chapter and season immediately, reloading a save through a weather unload re-checks the
  chapter even at a nearby in-game time, and saves that already hold a chapter's exact season/cycle
  pair without flags still report that chapter.

## v0.2.0

- **Big change: the mod no longer makes its own weather.** The old Markov weather cycle (cycle
  speed, climate presets, "trigger next transition") is gone. The game's own weather system now
  runs, as Rockstar designed it.
- **What was actually wrong:** GTA VI picks each day's weather from the season of the story
  chapter you reached (winter, spring, summer, autumn, each with Rockstar's own day patterns). On
  1.0.2.1 the game never moves to a new chapter's season, so a playthrough stays on the first
  chapter's winter, which is mostly clear skies by design (that is the "stuck on sunny"). Saves keep
  that winter too.
- **The fix:** every few seconds the mod reads the chapter flags and the active season through the
  game's own script commands, and when you have reached a chapter with a later season it asks the
  game for that season with the same command the game's scripts use. Once per chapter and again
  after a load, only forward, never over a season a mission chose, never during a mission or
  cutscene.
- Chapter 1 stays winter (that is the game's design: few rainy days). From chapter 2 on you get
  spring, then summer and autumn, with more showers and storms the further you are.
- The menu shows the chapter reached, the active season and the weather now, and has one switch
  ("Story seasons", on by default).

## v0.1.8

- **Fixed: double presses in mod menus.** With several mods installed, one tap of an arrow key,
  Enter, the D-pad or A / Cross could count twice (moving two rows, or selecting and then closing
  the menu). Built on VIper 08494111, which stops the controller copy that older mods needed from
  being read a second time; one updated mod with a menu fixes it for every mod menu.

## v0.1.7

- **New controller chord: View + D-pad down** (hold it, 600 ms) opens the mod menus, instead of L3 + R3, which also is the game's focus mode. Change it with `pad_menu_chord` under `[viper]` in this mod's settings (for example `"L3+R3"` for the old one), and `pad_menu_hold_ms` for the hold time. Every mod uses the same chord. Arrow keys and controller buttons count once in menus. New: `game_language` under `[viper]` runs the game in any of its 13 languages, Japanese included (VIper 3b3fe10f).

## v0.1.6

- **Controller menus work alongside every other mod**: **L3 + R3** opens the newest mod's "VIper Mods" picker even when older mods are installed, and while any mod menu is open the game gets no controller or menu-key input at all (B no longer punches, D-pad up no longer opens the phone) until you let go of the buttons. Native DualSense under every runtime, LARP included (VIper 707533a1).

## v0.1.5

- **Controller menus**: this mod's menu now works with a controller, a native DualSense included. Press **L3 + R3** to open it (with several mods, pick it in the "VIper Mods" list); the D-pad or left stick moves, A / Cross selects, B / Circle goes back, LB / RB change pages, and L3 + R3 closes it. `[viper] pad_menu = false` in its settings turns this off (VIper aa18256e).

## v0.1.4

- **Fix: no more crash when the menu opens.** The previous release was built on a VIper menu change (text that shrinks to fit) that made the game crash with a "device removed" error whenever this mod's menu opened. The menu is back to the VIper 0.2.24 one; your keys and settings are kept (VIper 8711262f).

## v0.1.3

- Built on VIper framework 9d713180: menu text that is too long now shrinks, then ends in "…".
- No change to what the mod does or to its keys.

## v0.1.2

- Built and published by the VIper mod CI: GitHub Actions builds the DLL from this repository
  and signs a build attestation that the marketplace checks. No gameplay changes.

## v0.1.1

- First release built from this repository (moved out of the VIper monorepo, where it was
  `mods/examples/weather-fix`). Same behaviour as the store's v0.1.1.
