# cardwatch

cardwatch fetches Indian credit card statements from Gmail, checks them and tracks your spending, all on your Mac. It's a private alternative to letting an app like CRED read your inbox.

- **Statements:** it downloads statement PDFs with read-only Gmail access, reads every transaction and checks that the totals add up. It also flags fees and duplicate charges.
- **Unbilled spend:** it reads the banks' transaction alert emails, so purchases show as unbilled before the statement arrives. They never count toward any total.
- **Payments:** it marks bills paid from bank and CRED receipts, or from the next statement.
- **Limits and fees:** it shows how much of each credit limit you've used, and your progress toward each annual fee waiver.
- **Discord:** it sends due reminders, plus a message for large purchases, possible double charges and charges that never posted.
- **Dashboard:** it serves one at <http://127.0.0.1:7733>, built into the program.

Nothing leaves your Mac except the Discord messages. They carry no merchant names, addresses or full card numbers. Secrets live in the macOS Keychain.

**Supported banks:** HDFC, ICICI and Axis. The parsers were built against a few statement layouts from these banks, so another card's statement may not parse. `cards.sample.toml` lists made-up cards.

## Setup

You need macOS, Rust, Node and pnpm.

```sh
cp cards.sample.toml cards.toml   # set each card's last4; add a [card.fee] table to track a fee waiver
```

Store secrets in the Keychain. Leaving `-w` without a value makes `security` prompt for it, so it never lands in your shell history.

```sh
security add-generic-password -U -s cardwatch-pdf-password -a hdfc  -w   # also icici, axis
security add-generic-password -U -s cardwatch-discord-webhook -a discord -w
```

**Connect Gmail.** Create a Google Cloud project, enable the Gmail API and create a **Desktop app** OAuth client. Publish the app with a home page and privacy policy, such as the pages in `docs/`. Apps left in Testing mode lose their sign-in every 7 days. Then store the client and sign in:

```sh
security add-generic-password -U -s cardwatch-google-client -a google -w "$(cat client_secret_*.json)"
rm client_secret_*.json
cardwatch login
```

**Install** the program and start it at login:

```sh
cargo install --path . --locked   # builds web/ and embeds it with cards.toml
cardwatch sync                    # first import
cardwatch install-agent           # launchd agent local.cardwatch runs `cardwatch serve`
launchctl kickstart -k gui/$(id -u)/local.cardwatch   # restart after a rebuild
```

The database is at `~/Library/Application Support/cardwatch/cardwatch.db`, and logs are in `~/Library/Logs/cardwatch`.

## Commands

| Command | What it does |
|---|---|
| `cardwatch serve [--port 7733] [--no-schedule]` | Dashboard and API, with a sync and reminders at startup and 09:00 |
| `cardwatch sync [--dry-run]` | Fetch statements, receipts and alerts from Gmail |
| `cardwatch ingest <PDF>... [--no-notify]` | Read local statement PDFs |
| `cardwatch remind [--dry-run] [--today YYYY-MM-DD]` | Send pending Discord messages |
| `cardwatch paid <card-id> [--statement YYYY-MM-DD]` | Mark a statement paid by hand |
| `cardwatch status` | Each card's latest statement |
| `cardwatch login` | Sign in to Gmail again |
| `cardwatch install-agent [--no-load]` | Write and load the launchd agent |

Every command accepts `--db <path>` and `--cards <cards.toml>`.

## Development

```sh
CARDWATCH_SAMPLES=$PWD/samples cargo test --release   
cargo clippy --release --all-targets -- -D warnings
CARDWATCH_SKIP_WEB=1 cargo build                      # skip the web build

cd web && pnpm install
pnpm dev:mock     # dashboard with a mock API, no server needed
pnpm dev          # proxies /api to cardwatch on :7733
pnpm check && pnpm test && pnpm build
```

## License

The code in this repository is [MIT](LICENSE) licensed. That includes the dashboard components in `web/src/components/ui` and `web/src/lib/{motion,use-motion,utils}.ts`, which come from the lumen registry.

cardwatch reads PDFs with [MuPDF](https://mupdf.com) through the [`mupdf`](https://github.com/messense/mupdf-rs) crate, and both are AGPL-3.0. Cargo downloads them when you build, and they are not part of this repository. A built `cardwatch` binary links MuPDF, so if you give that binary to others, or let others use a modified version over a network, you must meet the AGPL-3.0 for the whole program, including offering its source. Artifex also sells a commercial MuPDF license.
