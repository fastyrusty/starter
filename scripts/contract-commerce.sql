-- A paid order with two lines, its payment, a partial refund and the entitlements, for the contract
-- check of a commerce build (scripts/contract-check.sh with EXTRA_SCOPES=orders:read). Amounts are
-- integer minor units and add up as ui8kit/contract's program checks want (line total =
-- quantity x (unit price - unit discount); subtotal = sum of lines; total = subtotal - discount,
-- tax inclusive). The same file in fastyrusty/starter and fastygo/laravel-starter.
INSERT INTO commerce_orders (id, number, status, currency, customer_id, customer_email, storefront, region, customer_country,
  subtotal_minor, discount_minor, tax_minor, total_minor, tax_display, terms_version, paid_at, version, created_at, updated_at)
VALUES ('cc_order_1', 'CC-0001', 'paid', 'RUB', 'cc_customer_1', 'buyer@example.com', 'main', 'ru', 'RU',
  490000, 0, 81667, 490000, 'inclusive', '2026-12', '2026-12-11T10:05:00Z', 2, '2026-12-11T10:00:00Z', '2026-12-11T10:05:00Z');
INSERT INTO commerce_order_lines (id, order_id, position, product_id, offer_id, seller_id, title, product_slug, license_type,
  license_title, quantity, unit_price_minor, unit_discount_minor, total_minor, tax_category, tax_rate_bp, tax_mode, tax_minor,
  sale_model, commission_minor, support_months)
VALUES
  ('cc_line_1', 'cc_order_1', 1, 'cc_product_1', 'cc_offer_1', 'cc_seller_1', 'Starter kit', 'starter-kit', 'regular',
   'Regular license', 1, 390000, 0, 390000, 'digital', 2000, 'inclusive', 65000, 'agent', 39000, 6),
  ('cc_line_2', 'cc_order_1', 2, 'cc_product_2', NULL, NULL, 'Icon pack', 'icon-pack', NULL,
   '', 2, 60000, 10000, 100000, 'digital', 2000, 'inclusive', 16667, 'principal', 0, 0);
INSERT INTO commerce_payments (id, order_id, provider, method, provider_payment_id, status, amount_minor, currency, attempt,
  idempotency_key, version, created_at, updated_at)
VALUES ('cc_payment_1', 'cc_order_1', 'yookassa', 'bank_card', 'pay-123', 'succeeded', 490000, 'RUB', 1, 'cc-pay-1', 2,
  '2026-12-11T10:01:00Z', '2026-12-11T10:05:00Z');
INSERT INTO commerce_refunds (id, payment_id, order_id, provider, status, reason, note, amount_minor, currency, requested_by,
  version, created_at, updated_at)
VALUES ('cc_refund_1', 'cc_payment_1', 'cc_order_1', 'yookassa', 'pending', 'buyer_request', 'Icon pack not needed', 100000,
  'RUB', 'operator', 1, '2026-12-11T11:00:00Z', '2026-12-11T11:00:00Z');
INSERT INTO commerce_entitlements (id, customer_id, order_id, order_line_id, product_id, offer_id, license_type, code, status,
  support_until, granted_at, version, created_at, updated_at)
VALUES ('cc_ent_1', 'cc_customer_1', 'cc_order_1', 'cc_line_1', 'cc_product_1', 'cc_offer_1', 'regular', 'CC-LIC-0001', 'active',
  '2027-06-11T10:05:00Z', '2026-12-11T10:05:00Z', 1, '2026-12-11T10:05:00Z', '2026-12-11T10:05:00Z');
