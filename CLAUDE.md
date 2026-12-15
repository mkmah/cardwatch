# cardwatch

- Never print, log or commit statement text, passwords, tokens, the webhook URL or real card numbers. Tests and fixtures use `cards.sample.toml` numbers only. `cards.toml` and `samples/` stay gitignored.
- Discord messages never include merchant names, personal names, addresses or full card numbers.
- Money is integer paise. Alert-email (unbilled) amounts never enter any total; statements are the source of truth.
- Don't send to Discord or POST to the real server (127.0.0.1:7733) while developing. Copy the real DB before a real `cardwatch sync`.
- `web/src/components/ui`, `web/src/lib/{motion,use-motion,utils}.ts` are vendored from the lumen registry: don't edit or reformat.
- Before committing: `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`, `CARDWATCH_SAMPLES=$PWD/samples cargo test --release`, and in `web/`: `pnpm check && pnpm test && pnpm build`.
- After a change, reinstall: `cargo install --path . --locked && launchctl kickstart -k gui/$(id -u)/local.cardwatch`.
