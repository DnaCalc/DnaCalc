# Publishing DNA Calc - Formula Explorer and DNA Calc: the owner's steps (dc-ysl.5)

The plan is `docs/plan/PUBLISHING_PLAN.md`; the tools are `cargo xtask site`
(`tools/xtask-harness/src/site.rs`), `deploy/host/dnacalc-site-receive` and `deploy/caddy/`. The
nightly build publishes `content` after every night that passes (owner, 2026-12-22;
`tools/xtask/src/nightly.rs`). Every other publish is run or approved by the owner.

| Site | Host | Root on the host |
|---|---|---|
| `content` (DNA Calc site: home, product pages, downloads, articles, the app) | dnacalc.com (www.dnacalc.com redirects; since 2026-11-25) | `/srv/dnacalc-site/content/current` |
| `calc` (DNA Calc app only; served at the apex until 2026-11-25, kept for rollback) | none | `/srv/dnacalc-site/calc/current` |
| `onecalc` (DNA Calc - Formula Explorer) | onecalc.dnacalc.com | `/srv/dnacalc-site/onecalc/current` |

**Route** (owner, 2026-11-08): everything runs on the site host dna-koderbot, as `koderbot`, in a
run folder under `~/codex-runs/` holding a fresh clone of the pushed master. The release is
packed, smoked in both browsers and switched there; nothing is built on Windows or in WSL, and
the `~/projects` clones other sessions use are not touched. The host has the workspace's Rust
(1.94.1) with the wasm32 target, the wasm-bindgen 0.2.117 CLI, Node 24 and python3. The smoke
browsers are the `chromium` and `firefox` snaps (`/snap/bin/chromium.chromedriver`,
`/snap/bin/geckodriver`), kept apart from the browsers the UI lanes keep in `~/.local/bin`.

## 0. Before the first public publish

The licence review (`docs/plan/THIRD_PARTY_REVIEW.md`, section 3) lists code in the wasm that a
notice cannot cover (rows 1 to 7). The owner rules on each before the first public binary.

## 1. One-time setup on the host

On dna-koderbot as `koderbot`, which has sudo. Nothing here touches users, sudoers, ssh, keys or
the firewall. Done on 2026-11-08 except where a step says otherwise; repeat a step only if its
check fails.

```text
ssh -t dna-koderbot
  # The release root, writable by koderbot, readable by Caddy.
  sudo install -d -o koderbot -g koderbot -m 755 /srv/dnacalc-site

  # The smoke browsers and their drivers (each snap ships the driver for its own browser).
  sudo snap install chromium firefox
  /snap/bin/chromium.chromedriver --version; /snap/bin/geckodriver --version

  # A run folder with a fresh clone of the pushed master (section 2 makes one per publish).
  R=~/codex-runs/site-publish/$(date -u +%Y%m%dT%H%M%SZ); mkdir -p $R
  git clone https://github.com/DnaCalc/DnaCalc.git $R/repo && cd $R/repo
  git config user.name '<your name>'; git config user.email '<your email>'   # for published.json

  # The receiver. `site publish` and `site rollback` refuse one that is not the clone's copy.
  install -m 755 deploy/host/dnacalc-site-receive ~/bin/dnacalc-site-receive
```

Then publish both sites once (section 2, up to `site publish`), so each `current` exists, and only
then point Caddy at them (done on 2026-10-30; the site files were last updated 2026-11-07):

```text
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  sudo cp -p /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak.$stamp
  sudo install -d -m 755 /etc/caddy/dnacalc
  sudo install -m 644 deploy/caddy/headers.caddy deploy/caddy/sites.caddy /etc/caddy/dnacalc/
  # In /etc/caddy/Caddyfile, use one import for the DNA Calc and Formula Explorer site blocks:
  # import /etc/caddy/dnacalc/*.caddy
  sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile   # must say Valid
  sudo systemctl reload caddy
```

Confirm that `onecalc.dnacalc.com` resolves to the host (`92.222.230.210`) and serves Formula Explorer over HTTPS.

## 2. Each publish (one site at a time)

All on the host, at a terminal (`ssh -t`), in a new run folder:

```text
ssh -t dna-koderbot
  export CHROMEDRIVER=/snap/bin/chromium.chromedriver GECKODRIVER=/snap/bin/geckodriver
  R=~/codex-runs/site-publish/$(date -u +%Y%m%dT%H%M%SZ); mkdir -p $R
  git clone https://github.com/DnaCalc/DnaCalc.git $R/repo && cd $R/repo   # origin/master's tip
  git config user.name '<your name>'; git config user.email '<your email>'
  cmp deploy/host/dnacalc-site-receive ~/bin/dnacalc-site-receive \
    || install -m 755 deploy/host/dnacalc-site-receive ~/bin/dnacalc-site-receive
  cargo xtask site pack calc               # target/site/calc/<release>/, .tar and .pack.json
  cargo xtask site smoke calc              # the smoke suite in headless Chromium and Firefox
                                           # against the packed release, under the site's headers
  cargo xtask site publish calc --release target/site/calc/<release> --dry-run --live https://dnacalc.com
  cargo xtask site publish calc --release target/site/calc/<release> --local
  cargo xtask site verify calc --url https://dnacalc.com/ --release target/site/calc/<release>
  cargo xtask app smoke classic-preview --url https://dnacalc.com/
  git add deploy/site/published.json && git commit -m "dc-ysl: publish calc <release>"
  git pull --no-rebase && git push
```

For DNA Calc - Formula Explorer, use `onecalc` and `https://onecalc.dnacalc.com/`.

`site publish --local` refuses a release packed from a tree with changes, one whose smoke has not
passed, an installed receiver that is not the clone's `deploy/host/dnacalc-site-receive`, and runs
only at a terminal. The receiver refuses a tar whose files are not its build.json's, a release
already on the host, and any entry tarfile's data filter refuses; it switches `current` and
`previous` atomically under a lock. Caddy needs no reload.

## 3. Rollback

On the host, in the latest run folder's clone (`cd ~/codex-runs/site-publish/<stamp>/repo`):

- **One step back:** `cargo xtask site status calc` shows `current` and `previous`; `cargo xtask
  site rollback calc --local --release <previous>` switches back (it passes the current release it
  read, so a concurrent switch is refused). Immediate, no reload; no release or asset is deleted.
- **Without the tool:** `cd /srv/dnacalc-site/calc && ln -sfn releases/<r> current.tmp && mv -T
  current.tmp current`.
- **The Caddy change itself:** `sudo cp -p /etc/caddy/Caddyfile.bak.<stamp> /etc/caddy/Caddyfile`,
  `sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile`, `sudo systemctl reload
  caddy`. The old content under `/srv/dnacalc` is left in place, so the old blocks work again.

## 4. The Handbook (handbook.dnacalc.com)

The Handbook (repository DnaCalc/ExcelFunctionsHandbook) is a static folder, not one of the
receiver's sites. Its site block is `deploy/caddy/handbook.caddy`; its root is
`/srv/handbook-site/current`, a symlink to one folder under `/srv/handbook-site/releases/`.
The evaluation and contribution server (`tools/efh-api`) is not run on the host, so the site block
answers `/api/eval` and `/api/contributions` with 503 and the contribution form says so.

It is built on dna-koderbot itself, in a run folder, never in the `~/projects` clones other
sessions use. The host has Rust 1.94.1 with the wasm target, wasm-bindgen 0.2.117 and Node 24.

```text
ssh dna-koderbot
  R=~/codex-runs/handbook-publish/<handbook commit 7>; mkdir -p $R
  git clone https://github.com/DnaCalc/ExcelFunctionsHandbook.git $R/repo && cd $R/repo
  git checkout <handbook commit>
  git -C ~/projects/DnaCalc/DnaCalc archive <revision in tools/efh-engine/source.json> --output=$R/source.tar
  python3 tools/efh-engine/build.py --archive $R/source.tar --work $R/build
  M=tools/efh-site/Cargo.toml
  cargo test --locked --manifest-path $M
  cargo run --release --locked --manifest-path $M -- build      # then check, check-links, check-claims
  node tools/efh-engine/check-examples.mjs $R/examples.json     # "failures": []
```

`site/build/api/build.json` must name the commit with `"source_tree_state": "clean"`. To look at
the pages before switching, copy `site/build` to this machine and serve it locally in a browser.

Switch (release = `<UTC stamp>-<first 12 of the Handbook commit>`), on the host:

```text
d=/srv/handbook-site/releases/<release>; test ! -e $d && cp -r $R/repo/site/build $d && chmod -R a+rX $d
cd /srv/handbook-site && { [ -L current ] && ln -sfn "$(readlink current)" previous || true; } && ln -sfn releases/<release> current.tmp && mv -T current.tmp current
curl -sS https://handbook.dnacalc.com/api/build.json      # source_revision is the published commit
```

First time only: `sudo install -d -o koderbot -g koderbot -m 755 /srv/handbook-site/releases`, then
back up the Caddyfile and `/etc/caddy/dnacalc`, `sudo install -m 644 handbook.caddy
/etc/caddy/dnacalc/`, validate and reload as in section 1. Rollback: point `current` at `previous`
the same way; no reload.

## 4a. Updates of installed programs (dnacalc.com/updates)

The design and the steps of a release are in `docs/architecture/APP_UPDATES.md`. Two things are done once.

**The two keys.** On your own computer, never in an agent's session. minisign is one small program, from
https://jedisct1.github.io/minisign/:

```text
  minisign -G -E -p dnacalc-update.pub -s dnacalc-update.key                 # the key in use; it asks for a password
  minisign -G -E -p dnacalc-update-spare.pub -s dnacalc-update-spare.key     # the spare
```

Keep the two `.key` files apart from each other, the spare one on a medium that is not connected. Give the project the second line
of each `.pub` file, which starts with `RW` and is no secret; they go into `apps/dna-calc-desktop/update-keys.txt`. Whoever has a
`.key` file and its password can have every installed DNA Calc install what they like. Without both keys, nobody can update
an installed DNA Calc any more, and everybody has to install anew.

Each release: `minisign -S -s dnacalc-update.key -m release.json`, which writes `release.json.minisig`.

**The folder on the site host.** Done on 27 December 2026.

```text
  sudo install -d -o koderbot -g koderbot -m 755 /srv/dnacalc-site/updates
  # Then the route, as in section 1: back up, install sites.caddy, validate, reload.
```

## 5. Reports from people who use DNA Calc (dnacalc.com/feedback)

`deploy/feedback` is a small program without dependencies. Caddy passes `POST /feedback` on to it, and it adds each report to
`/var/lib/dnacalc-feedback/<day>.jsonl`: the text the person saw, and the time. It stores no network address. Until it runs, the
box in DNA Calc says that the report was not taken and gives the person their words back.

First time, and again when `deploy/feedback` changes, in a fresh clone on dna-koderbot:

```text
  cargo test --manifest-path deploy/feedback/Cargo.toml
  cargo build --release --manifest-path deploy/feedback/Cargo.toml
  sudo install -m 755 deploy/feedback/target/release/dnacalc-feedback /usr/local/bin/
  sudo install -m 644 deploy/host/dnacalc-feedback.service /etc/systemd/system/
  sudo systemctl daemon-reload && sudo systemctl enable dnacalc-feedback && sudo systemctl restart dnacalc-feedback
  # Then the route, as in section 1: back up, install sites.caddy, validate, reload.
  curl -sS https://dnacalc.com/feedback -H 'Content-Type: text/plain' --data 'A test from the owner'   # says: received
  sudo sh -c 'cat /var/lib/dnacalc-feedback/*.jsonl'                                                  # the reports
```

Some reports hold an email address, so the folder is readable by root only; do not copy it into a repository. To stop taking reports: `sudo systemctl disable --now dnacalc-feedback`.

**Before dnacalc.com goes behind Cloudflare's proxy** (needs the owner's yes, together with switching the proxy on): install the
`sites.caddy` that has the `@cloudflare` lines, as in section 1. Without them the receiver takes everybody who comes through one
Cloudflare address for one sender, and stops them all after 10 reports in an hour. It does no harm while the proxy is off, and the
receiver itself does not change.

- First compare the addresses in `sites.caddy` with https://www.cloudflare.com/ips-v4 and https://www.cloudflare.com/ips-v6. If
  Cloudflare has added some, add them, or its visitors from there count as one again.
- After switching, send one test report as above. It should say `received`.

**When a person asks to have a report deleted.** The About page promises it, and tells them to ask through the same box with the day and
a few words of the report, or their email address. So look for such requests whenever you read the reports. On dna-koderbot:

```text
  sudo grep -rniF -- '<their words or address>' /var/lib/dnacalc-feedback/      # file:line:report, their request too
  sudo systemctl stop dnacalc-feedback                                         # so that no report comes in meanwhile
  sudo sed -i '<line>d' /var/lib/dnacalc-feedback/<day>.jsonl                   # last line first, when there are several
  sudo systemctl start dnacalc-feedback
  sudo grep -rniF -- '<their words or address>' /var/lib/dnacalc-feedback/      # nothing left
```

Delete the request as well, and only what clearly fits it: if it could mean several reports and there is an address, ask. Then the copies:

- The receiver makes none, and neither its log nor Caddy's configuration for it holds a report's text.
- Keep it so: whoever copies a report elsewhere (an issue, a note, a backup, the tracker) copies it without the email address and with the
  time it was received, so that it can be found by that time. Search those places for the time, and delete the text there too.
- The hosting company very probably copies the whole disk each evening at about 19:10 SAST (seen in the host's log on 2026-12-25, not
  confirmed). Those copies expire by themselves; the owner can see in the company's control panel how long they are kept. After a
  restore from one, delete again what was deleted since.
- A snapshot of the disk made by hand stays until somebody deletes it. Look for one in the control panel, and delete it when it is no
  longer needed.
- If a reply was sent, delete the mail that quotes the report.
