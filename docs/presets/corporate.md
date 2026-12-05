# Preset: corporate

A studio or company site: services, case studies, team, free-form pages and a contact form
whose messages land in the admin as leads.

Run: `make dev PRESET=corporate` · code: `src/presets/corporate.rs` · views:
`resources/views/corporate/` · schema: `database/migrations/2026_12_04_000005_create_corporate_tables.rs`.

## Public pages

| URL | Content |
|---|---|
| `/` | hero, published services, three latest cases, team, call to action |
| `/services`, `/services/{slug}` | published services (Markdown body, "from" price) and related cases |
| `/cases`, `/cases/{slug}` | published case studies |
| `/team` | team members ordered by `position` |
| `/p/{slug}` | published pages (About, Privacy, ...) |
| `/contact` | form → `leads` (validated by `LeadInput`, throttled to 5/min per client) |

## Admin

| Resource | Notes |
|---|---|
| Pages | Markdown body, `show_in_nav`, publish/unpublish bulk actions, "open on site" link |
| Services | icon name from the UI kit, money "price from", position |
| Cases | relation to a service, cover image, completion date |
| Team | photo, role, bio, position |
| Leads | status new → contacted → won/lost; bulk "mark contacted", row action "mark won" |
| Settings | free key/value pairs (all presets) |

Dashboard widgets: leads, services, cases, team counts.

## Customise

- Texts on the home page: `resources/views/corporate/home.html`; tagline and default site
  name: `Preset::tagline` / `Preset::default_name` in `src/presets/mod.rs` (or `SITE_NAME`).
- Navigation: `Preset::nav()`.
- Demo content: `seed()` in `src/presets/corporate.rs` (runs once, when `services` is empty).
- Lead notifications by email are not wired; add a mailer call in `contact_store`.
