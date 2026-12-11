# Export checklist (before the first public push)

This repository is developed locally. The public repository starts from a
fresh history with a single commit made by the project's identity, not by
a person. The local history (personal author names and e-mails,
intermediate states) is never pushed.

Decided: the name is "LogAgent Community", the license is AGPL-3.0-only,
contributors sign the CLA (docs/CLA.md).

## 1. Fill in the placeholders

- [x] GitHub links point to `DuoHuman/logagent-community`
      (About screen, README, CHANGELOG, CLA workflow, issue template).
- [x] Owner "DuoHuman" (no address) and governing law in `docs/CLA.md`.
- [ ] **A lawyer has reviewed `docs/CLA.md`**; then remove the draft note at
      its top.
- [x] Contacts in `SECURITY.md` and `CODE_OF_CONDUCT.md` go to GitHub
      private vulnerability reporting (no e-mail address).

## 2. Pre-publish checks (on the local branch)

- [ ] `bash scripts/leak-check.sh` passes; review every allow-list entry in
      `scripts/leak-allowlist.txt` once more.
- [ ] UI: `cd ui && npm ci && npm test && npm run build`.
- [ ] Rust: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
      `cargo test`.
- [ ] `cargo deny check` passes (see `deny.toml`; the two ignored advisories
      are still justified).
- [ ] Only assets made for this project or with a recorded license
      (`CREDITS.md`, `NOTICE`). Screenshots in `docs/screenshots/` are from
      mock mode only.
- [ ] `vendor/tao` stays in (the patched source must be published with the
      program under the AGPL).

## 3. Create the fresh repository (one commit, project identity)

Use `git archive`, not an orphan branch: an orphan branch keeps the old
objects in the same repository, and they can leak with a careless push.

```sh
# Everything committed? Then export the tree of the release branch:
git -C <local repo> archive --format=tar --prefix=logagent-community/ <branch> \
  | tar -x -C /path/to/export

cd /path/to/export/logagent-community
git init -b main
git add -A
git -c user.name="LogAgent Community" \
    -c user.email="<project address>" \
    commit -m "LogAgent Community 0.1.0"
```

Use a project address (for example the organisation's GitHub `noreply`
address or a project mailbox), never a personal one. With `-c` the same
identity is the author and the committer.

## 4. Check the fresh repository

- [ ] Exactly one commit: `git rev-list --count HEAD` prints `1`.
- [ ] Only the project identity, as author and as committer:

  ```sh
  git log --format='%ae'          # author e-mail: only the project address
  git log --format='%ce'          # committer e-mail: the same
  git log --format='%an | %cn'    # names: only "LogAgent Community"
  ```

- [ ] No personal names or addresses anywhere in the tree:
      `git grep -n -i -e '<your name>' -e '<your e-mail>'` prints nothing.
- [ ] Secrets scan over the full history (here: the one commit):
      `gitleaks git --redact --verbose .` reports no leaks.
- [ ] Leak guard once more on the exported tree:
      `bash scripts/leak-check.sh`.
- [ ] Build from the exported tree on a clean machine (or let CI do it after
      the push).

## 5. Publish

1. Create the empty repository `DuoHuman/logagent-community` on GitHub (no
   README, no license: they come from the commit).
2. `git remote add origin https://github.com/DuoHuman/logagent-community.git`
   and `git push -u origin main`.
3. Settings: enable private vulnerability reporting (Security tab), enable
   Actions, and create the unprotected branch `cla-signatures` for the CLA
   bot (`git push origin main:cla-signatures`); the bot writes
   `signatures/cla.json` there.
4. Protect `main`: pull requests only, required checks CI and CLA.
5. Tag the release: `git tag v0.1.0 && git push origin v0.1.0`. The Release
   workflow builds unsigned installers into a draft release; review it and
   publish it by hand. Signing secrets are listed at the top of
   `.github/workflows/release.yml`.
