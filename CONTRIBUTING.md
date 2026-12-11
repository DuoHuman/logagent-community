# Contributing to LogAgent Community

Thank you for helping. Bug reports, translations, fixes and features are all
welcome. Please open an issue before a large change so we can agree on the
approach first.

## Contributor License Agreement (required)

Every contributor signs the [Contributor License Agreement](docs/CLA.md)
once, before the first pull request can be merged. A bot (CLA Assistant
Lite) comments on your first pull request; you sign by replying with:

> I have read the CLA Document and I hereby sign the CLA

Why: LogAgent Community is published under the AGPL-3.0. The project owner
also publishes a separate commercial edition, LogAgent Pro. The CLA gives
the owner the right to use your contribution in both, including under
other licenses. You keep the copyright in your contribution, and the
contribution stays available in LogAgent Community under the AGPL-3.0.
Read the CLA itself for the exact terms.

## Development setup

Requirements: Rust stable, Node.js 20+ with npm, and the platform
packages listed in [README.md](README.md#build-from-source).

```sh
git clone <your fork>
cd logagent-community/ui && npm ci && cd ..
cargo tauri dev            # Tauri 1.x CLI: cargo install tauri-cli --version "^1" --locked
```

or, without the CLI: `npm run dev` in `ui/` and `cargo run -p
logagent-community` in another terminal. `npm run dev:mock` in `ui/` runs
the interface in a browser with made-up data and no backend.

The app keeps its data in its own folder (see README, "Data"). Set
`LOGAGENT_COMMUNITY_HOME` to a scratch folder to keep test data away from
your real data.

## Before you open a pull request

All of these must pass; CI runs the same:

```sh
cd ui && npm test && npm run build && cd ..
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
bash scripts/leak-check.sh
```

`scripts/leak-check.sh` is a guard against names and modules that do not
belong in this repository. If it flags a word you really need, add an entry
with a reason to `scripts/leak-allowlist.txt` and explain it in the pull
request.

## Code style

- Rust: `cargo fmt`, no clippy warnings. Logic that can be tested without a
  window lives in the library (`src-tauri/src/lib.rs` and its modules) with
  unit tests; Tauri commands in the binary stay thin.
- Times are Unix milliseconds (UTC); days are local `YYYY-MM-DD`.
- New settings are checked in `src-tauri/src/settings.rs` and refused with
  a message when out of range, never clamped silently.
- UI: TypeScript, React function components, the existing components in
  `ui/src/components`. Every visible string goes through i18n with both
  `en.json` and `ru.json` (a test checks that the key sets match).
- No network requests the user did not start, no telemetry, no new data
  collection without a setting to turn it off. Privacy is a feature here.
- Small, focused commits with a message that says why.

## Translations

Interface strings are in `ui/src/i18n/locales/*.json`; tray and break
window strings in `src-tauri/src/i18n.rs` and `ui/public/break.js`. To add a
language, add it in all three places.

## Reporting security issues

Do not open a public issue; see [SECURITY.md](SECURITY.md).

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md).
