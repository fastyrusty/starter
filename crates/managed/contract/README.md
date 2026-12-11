# Vendored ui8kit/contract files

From [ui8kit/contract](https://github.com/ui8kit/contract) `public/` at commit `1d1ee4882ec4192016535c11d843d26a5910070f`
(package 0.7.0, Codex v0.4.0, profile managed/v1). Do not edit: run
`scripts/contract-sync.sh <commit>` to move the pin.

- `openapi.json`, `mcp-tools.json`: embedded in the binary, served at `/api/v1/openapi.json`
  (servers `/api/v1`, the order routes only on a commerce site) and `/api/v1/mcp-tools.json`
  (the tools the site's `POST /mcp` implements, without the `proposed` part).
- `*.schema.json`: read by `scripts/contract-check.py`, which validates the real answers of a
  running managed site against them (CI job `postgres`).
