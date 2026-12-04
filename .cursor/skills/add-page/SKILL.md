---
name: add-page
description: Add a public page (route, handler, MiniJinja template, test) to a preset. Use when the site needs a new URL.
---

# Add a public page

Example: `/pricing` in the `corporate` preset.

1. Handler in `src/presets/corporate.rs`:
   ```rust
   pub async fn pricing(session: Session) -> laravel::Result<View> {
       let services = published("services", "position").await?;
       Ok(render(&session, "site::corporate.pricing", "/pricing", json!({"services": services})))
   }
   ```
   `render` adds `site`, `active` and `status` for the layout. For forms take `request: Request`
   and call `request.validate::<TypedInput>().await?`; redirect with
   `Redirect::to("/x").with("status", "Saved.")`.
2. Route in the preset's `routes()`: `route.get("/pricing", pricing);`
   (POST routes: add `.middleware(Throttle::per_minute(10).bucket("pricing"))`).
3. Template `resources/views/corporate/pricing.html`:
   ```jinja
   {% extends "site::layout" %}
   {% import "ui::components" as ui %}
   {% set title = "Pricing" %}
   {% block content %}
   <section class="py-16 mx-auto w-full max-w-6xl px-4 md:px-8 space-y-6">
     <h1 class="text-3xl font-bold">Pricing</h1>
     <div class="grid gap-6 md:grid-cols-3">
       {% for s in services %}{% call ui.card(s.title) %}<p class="p-6">{{ s.price_from_cents|money }}</p>{% endcall %}{% endfor %}
     </div>
   </section>
   {% endblock %}
   ```
4. Navigation: add `NavItem { label: "Pricing", url: "/pricing" }` to the preset in `Preset::nav()` (`src/presets/mod.rs`).
5. Test in `tests/presets.rs`: `app.get("/pricing").await.assert_ok().assert_see("Pricing");`
6. `make css` (new classes), `make verify`; `make smoke PRESET=corporate` (add the path to `PAGES` in `scripts/smoke.sh`).
