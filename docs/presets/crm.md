# Preset: crm

Companies, contacts and deals with a drag-and-drop pipeline.

Run: `make dev PRESET=crm` · code: `src/presets/crm.rs` (+ `board.rs`) · views:
`resources/views/app/` · schema: `database/migrations/2026_12_04_000002_create_crm_tables.rs`.

## Pages

| URL | Content |
|---|---|
| `/` | public landing page |
| `/app` | pipeline board (admin login required): one column per stage, drag a card (or use its move buttons / Alt+arrow keys) to change its stage and order |
| `POST /app/deals/move` | JSON `{task, column, position}` from `ui.js` (`MoveInput`), CSRF header required |

Stages: lead, qualified, proposal, won, lost (`STAGES` in `crm.rs`).

## Admin

| Resource | Notes |
|---|---|
| Companies | website (URL validated), industry select, notes |
| Contacts | company relation, status lead/customer/churned, bulk "mark customer" |
| Deals | money amount + currency, stage, expected close date, bulk won/lost, row "mark won" |

Widgets: companies, contacts, open deals, won amount (USD).

## Customise

Change stages in `STAGES` and the `one_of(...)` rule in `DealInput` together. Card text is
built in `pipeline()`.
