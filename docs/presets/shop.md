# Preset: shop

A small catalog with a session cart and a checkout that creates an order. There is no
payment step: orders arrive with status `new` and the shop owner follows up.

Run: `make dev PRESET=shop` · code: `src/presets/shop.rs` · views: `resources/views/shop/` ·
schema: `database/migrations/2026_12_04_000006_create_shop_tables.rs`.

## Public pages

| URL | Content |
|---|---|
| `/` (`?category=slug`) | active products, category filter |
| `/products/{slug}` | product, Markdown description, attributes from `attributes_json`, add to cart |
| `POST /cart/add`, `POST /cart/update` | `CartInput` (quantity 0–99, capped by stock); cart lives in the session |
| `/cart` | lines, totals, quantity update (0 removes) |
| `/checkout`, `POST /checkout` | `CheckoutInput` → `orders` + `order_items` and the stock decrement in one transaction; a cart above the stock or with mixed currencies goes back to `/cart` with a message; the decrement is `stock = stock - n WHERE stock >= n`, so a concurrent order that took the stock aborts with 409 and nothing is written (10/min per client) |
| `/orders/{number}` | confirmation, visible only to the session that placed the order |

## Admin

| Resource | Notes |
|---|---|
| Products | money price + currency, stock, category, image, status draft/active/archived, JSON attributes |
| Categories | slug `/admin/r/categories` |
| Orders | status new/paid/shipped/completed/cancelled, bulk "mark shipped", row "mark paid" |
| Order items | read-only list |

Widgets: products, new orders, revenue (USD, not cancelled), low stock (< 5).

## Adding payments

Put the provider call in `checkout_store` after the order is inserted (status `new`), redirect
to the provider, and add a webhook route that sets `status = paid`. Keep amounts in cents.
An order has one currency: checkout refuses carts that mix currencies.
