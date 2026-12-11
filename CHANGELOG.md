# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-10

First public release.

### Added

- Recorder: active application, executable path and window title once per
  second (Windows); away from the operating system's idle time; sleep and
  locked sessions; segments written on every change and at least every
  5 minutes. No keyboard or mouse hooks, no screenshots.
- ActivityWatch-compatible server on `127.0.0.1:5600` for the browser
  extension (aw-watcher-web); website URL and domain attached to browser
  activity. Browser events follow the privacy switches.
- Categories with rules (application, executable, window title, domain), 18
  starter categories shown in the interface language until renamed, a list
  of uncategorized activity to assign.
- Home, Timeline and Analytics (day and week), day review with a note.
- Calendar: planned blocks and read-only `.ics` calendars from a file or a
  URL.
- Break reminders (micro, short, long) on active time, with warning,
  postpone, skip, do-not-disturb and quiet in full screen; break history and
  statistics. The counters survive a quick restart.
- XP, levels, streaks with freezes and achievements.
- Settings for everything above, applied at once; first-run introduction.
- English and Russian interface, including the tray menu and the break
  window; light and dark theme.
- Tray menu, start with the system, single instance.

[Unreleased]: https://github.com/DuoHuman/logagent-community/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/DuoHuman/logagent-community/releases/tag/v0.1.0
