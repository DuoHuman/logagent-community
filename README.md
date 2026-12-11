# LogAgent Community

LogAgent Community is a small, local activity recorder for the desktop. It
notes which application and window you are using, keeps the data in a SQLite
file on your own computer and shows you where your day went: a day view,
a timeline, weekly analytics, categories, a calendar with your own blocks
and imported `.ics` calendars, break reminders and a little progress game.

It speaks the [ActivityWatch](https://activitywatch.net/) API, so the
ActivityWatch browser extension can report the websites you visit.

Free software under the GNU AGPL-3.0. Windows is supported today; macOS and
Linux build and run, but do not record the active window yet.

| | |
|---|---|
| ![Home: today at a glance](docs/screenshots/home.png) | ![Timeline (dark theme)](docs/screenshots/timeline-dark.png) |
| ![Analytics for a week](docs/screenshots/analytics-week.png) | ![Breaks](docs/screenshots/breaks.png) |

(Screenshots are taken in mock mode with made-up data.)

## Features

- Active application, window title and (with the browser extension)
  website, recorded once per second without keyboard or mouse hooks.
- Away detection from the operating system's idle time; sleep and locked
  sessions are handled.
- Categories with simple rules (application, executable, window title,
  domain); 18 starter categories, your own rules win.
- Home, Timeline and Analytics (day and week) views; a day review with a
  short note.
- Calendar: your own planned blocks plus read-only `.ics` calendars from a
  file or an `http(s)://` / `webcal://` address.
- Break reminders (micro, short, long) counted on active time only, with
  postpone, skip and do-not-disturb.
- XP, levels, streaks and achievements, derived from your own data.
- English and Russian interface (window, tray and break window); light and
  dark theme.
- Everything is set in the Settings screen and applies at once.

## Privacy

All data stays on your computer. There is no account, no cloud, no
telemetry and no analytics. LogAgent Community makes exactly one kind of
outgoing request, and only when you start it: importing or refreshing a
calendar from an `http(s)://` or `webcal://` address downloads that `.ics`
file. There is no update check. The ActivityWatch-compatible server
listens on `127.0.0.1` only.

## What it records

| What | How |
|---|---|
| Active application, executable path, window title | Polled once per second (`GetForegroundWindow`). No hooks. |
| Website URL and domain | Only from the ActivityWatch browser extension, only while a browser window is active, never for incognito tabs. Window titles are never parsed for URLs. |
| Away from the computer | From the operating system's idle time (time since the last keyboard or mouse input). Away after 3 minutes without input (configurable). A locked session also counts as away. |
| Sleep | A gap in sampling (sleep, hibernate) ends the current segment; the gap itself is recorded as neither active nor away. |
| Category | At write time, from simple rules: application name or domain → category. A small starter set is included; your own rules win. Each category is labelled productive, neutral or distracting. |

Segments are written when the application, title, URL or domain changes,
when you go away, when the session locks, when the machine sleeps, when you
pause tracking or quit, and at least every 5 minutes.

## What it never records

- No content of what you type, and no counts of key presses or clicks. No
  keyboard or mouse hooks are installed; only the operating system's
  "time since last input" value is read.
- No screenshots, no webcam, no microphone.
- No URLs guessed from window titles.
- Its own windows, applications you put on the ignore list, and window
  titles of applications you mask (see Settings).

## Data

Everything lives in one folder that belongs to LogAgent Community only:

| OS | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\LogAgentCommunity` |
| macOS | `~/Library/Application Support/LogAgentCommunity` |
| Linux | `~/.local/share/logagent-community` |

Inside: `config.json`, `data/community.db` (SQLite), `logs/`. Set the
`LOGAGENT_COMMUNITY_HOME` environment variable to use another folder.

Main tables: `app_events` (activity segments, times in Unix milliseconds),
`afk_sessions` (away periods), `categories`, `category_rules`,
`activitywatch_buckets`, `activitywatch_events`, `settings`,
`schema_version`, `cm_planned_blocks` (your calendar blocks),
`cm_ics_sources` / `cm_ics_events` (imported `.ics` calendars, read-only),
`cm_day_notes` (day notes); for breaks and progress `cm_break_history`,
`cm_xp_ledger`, `cm_achievements`, `cm_active_days`. Days, hours and weeks
in the views are in the computer's local time zone.

## Install

Download the installer for your system from the project's Releases page
(https://github.com/DuoHuman/logagent-community/releases).
Release builds are not code-signed yet, so Windows SmartScreen and macOS
Gatekeeper will ask before the first start.

On Windows the app needs WebView2, which is preinstalled on Windows 10 and
11.

## Settings

Everything below is changed in the Settings screen and applies at once:
the break schedule and sounds, progress messages, window titles and full
URLs on or off, ignored applications and applications with hidden titles,
the away threshold and the language. These are stored in `config.json`,
which can also be edited by hand while the app is closed. (The theme is a
per-window preference kept by the interface itself.)

```json
{
  "tracking": { "enabled": true, "poll_interval_ms": 1000, "afk_threshold_secs": 180, "flush_interval_secs": 300 },
  "privacy": { "record_window_titles": true, "record_urls": true, "ignored_apps": [], "masked_title_apps": [] },
  "activitywatch": { "enabled": true, "port": 5600 },
  "autostart": false,
  "start_minimized": true,
  "language": "system",
  "onboarding_completed": true
}
```

The tray icon offers: open the window, pause/resume tracking, start with the
system, break now, do not disturb, quit.

## Breaks and progress

Timer breaks are counted on active time only (not while away, paused or
asleep): a micro break (20 s every 20 min), a short break (5 min every
60 min) and a long break (15 min every 120 min). A small window warns
60 s ahead and then shows the countdown with Postpone (5 min, at most
twice), Skip and Finish. When two kinds are due together the larger one
is taken and resets the smaller ones. Being away from the computer at
least as long as a break resets that kind. Breaks wait while "Do not
disturb" is on or a full-screen application is in front. Every break is
kept in `cm_break_history` with its outcome.

Progress: XP for active time (small, capped per day), completed breaks,
streak days (a day counts with at least 1 h of active time) and
achievements; levels, streaks with freezes (one per 7 streak days, at most
2, used automatically on a missed day). XP is stored in `cm_xp_ledger`
and can be recomputed from the data at any time.

```json
{
  "breaks": {
    "enabled": true,
    "micro": { "enabled": true, "interval_secs": 1200, "duration_secs": 20 },
    "short": { "enabled": true, "interval_secs": 3600, "duration_secs": 300 },
    "long":  { "enabled": true, "interval_secs": 7200, "duration_secs": 900 },
    "warning_secs": 60, "postpone_secs": 300, "max_postpones": 2,
    "quiet_in_fullscreen": true, "sounds": true,
    "dnd": { "enabled": false, "until": null }
  },
  "gamification": { "enabled": true, "streak_min_active_minutes": 60 }
}
```

## How metrics are calculated

Home, Analytics and the day review show four simple metrics. They are
computed from recorded activity, including the minutes not written to the
database yet (`src-tauri/src/db/metrics.rs`).

| Metric | Formula |
|---|---|
| Productivity, 0–100 | Active time weighted by the category type (productive = 1, neutral = 0.5, distractive = 0), divided by the active time that has a category. Time without a category is left out; its share is shown next to the score. |
| Distraction, % | Active time in distractive categories / all active time. |
| Focus, % | Active time inside focus blocks / all active time. A focus block is a run of activity of at least 25 minutes (`metrics.focus_min_minutes` in `config.json`, 5–240) from its first to its last minute, with no distractive activity and no away period; gaps shorter than the away threshold are allowed. Neutral and uncategorized activity can be part of a block. The number of blocks and the longest one are shown too. Blocks are cut at the start of a day. |
| Work / break | Active time / time of breaks that were completed or finished early, shown as `N : 1`, plus active minutes per break. Shown as "—" without breaks. |

A value is "—" when there is nothing to divide by. Commands:
`get_focus_metrics({start, end})` and
`get_metrics_series({startDate, endDate, group: "day" | "week"})`.

### Как считаются метрики

| Метрика | Формула |
|---|---|
| Продуктивность, 0–100 | Активное время с весом по типу категории (продуктивная = 1, нейтральная = 0,5, отвлекающая = 0), делённое на активное время, у которого есть категория. Время без категории не учитывается; его доля показана рядом. |
| Отвлечения, % | Активное время в отвлекающих категориях / всё активное время. |
| Фокус, % | Активное время внутри блоков фокуса / всё активное время. Блок фокуса — непрерывная работа не короче 25 минут (`metrics.focus_min_minutes`, 5–240) без отвлекающих категорий и без отсутствия; паузы короче порога отсутствия допускаются. |
| Работа / отдых | Активное время / время перерывов, завершённых полностью или досрочно (`N : 1`), и минуты работы на один перерыв. Без перерывов — «—». |

## ActivityWatch browser extension

1. Install "ActivityWatch Web Watcher" (aw-watcher-web) from the Chrome Web
   Store or Firefox Add-ons.
2. Start LogAgent Community. It serves the ActivityWatch API on
   `http://127.0.0.1:5600` (loopback only).
3. The extension finds the server on its default address. Its tab reports
   are stored as ActivityWatch events and attach the URL and domain to the
   browser activity LogAgent Community records.

If port 5600 is already taken (for example by ActivityWatch itself or by
another tracker), LogAgent Community logs a warning and keeps recording
without the browser link. Set `activitywatch.port` to use another port, and
point the extension at it if it supports that.

Implemented endpoints: `GET /health`, `GET /api/0/info`,
`GET /api/0/buckets/`, `GET|POST|DELETE /api/0/buckets/<id>`,
`GET|POST /api/0/buckets/<id>/events`,
`POST /api/0/buckets/<id>/heartbeat?pulsetime=<s>`.

## Build from source

Requirements:

- Rust stable and Node.js 20 or newer with npm.
- Windows: the MSVC toolchain and WebView2.
- Linux (Ubuntu 22.04): `libwebkit2gtk-4.0-dev libssl-dev libgtk-3-dev
  libayatana-appindicator3-dev librsvg2-dev`.
- macOS: the Xcode command line tools.

```sh
cd ui && npm ci && npm run build && cd ..   # the Rust build embeds ui/dist
cargo build --release --features custom-protocol
```

The binary is `target/release/logagent-community` (`.exe` on Windows).
Installers are made with the Tauri 1.x CLI:

```sh
cargo install tauri-cli --version "^1" --locked
cargo tauri build
```

## Development

With the Tauri 1.x CLI (starts Vite and the app, reloads the UI on save):

```sh
cd ui && npm ci && cd ..
cargo tauri dev
```

Without the CLI, run the two halves yourself; a debug build loads the UI
from the Vite dev server on `http://127.0.0.1:1420`:

```sh
cd ui && npm run dev          # terminal 1
cargo run -p logagent-community   # terminal 2
```

Mock mode runs the UI in a plain browser with made-up data and no backend
(the screenshots above were taken this way):

```sh
cd ui && npm run dev:mock     # then open http://127.0.0.1:1420
```

Tests and checks (CI runs the same):

```sh
cd ui && npm test && npm run build && cd ..
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
bash scripts/leak-check.sh
```

See [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## Community and LogAgent Pro

LogAgent Community is complete on its own and stays free software: it
records your activity, keeps it local and helps you look back at your day
and take breaks. LogAgent Pro is a separate, commercial edition by the same
author with additional features; see [duohuman.ai](https://duohuman.ai).
Nothing in Community is time-limited, and Community does not contact Pro.

| | Community | Pro |
|---|---|---|
| Source code | AGPL-3.0, public | proprietary |
| Price | free | paid |
| Data | local only | see the Pro site |
| Features | everything in this README | more, see the Pro site |

## License

Copyright (C) the LogAgent Community contributors.

This program is free software: you can redistribute it and/or modify it
under the terms of the GNU Affero General Public License, version 3 only,
as published by the Free Software Foundation. See [LICENSE](LICENSE).

Contributions are accepted under the [Contributor License
Agreement](docs/CLA.md); see [CONTRIBUTING.md](CONTRIBUTING.md).

`vendor/tao` is a patched copy of the tao crate under Apache-2.0 / MIT; see
[NOTICE](NOTICE). Sounds: see [CREDITS.md](CREDITS.md).
