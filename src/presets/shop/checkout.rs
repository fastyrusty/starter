//! Order rules of the shop, in one module: what is in the cart, whether it can be ordered,
//! the total, and writing the order. Handlers in `shop.rs` only call these; nothing else in
//! the starter decides prices, stock or order contents (ADR: "no DDD, except `checkout`").

use laravel::db::{self, col};
use serde_json::{Value, json};

use super::CheckoutInput;
use crate::data::{self, Record};
use crate::presets::CartLine;

/// The currency shown for an empty cart.
pub const DEFAULT_CURRENCY: &str = "USD";

/// A cart line joined with its active product.
#[derive(Clone, Debug)]
pub struct CartItem {
    pub product: Record,
    pub quantity: i64,
}

impl CartItem {
    #[must_use]
    pub fn unit_cents(&self) -> i64 {
        data::int(&self.product, "price_cents")
    }

    /// Price × quantity, saturating instead of overflowing on absurd prices.
    #[must_use]
    pub fn line_cents(&self) -> i64 {
        self.unit_cents().saturating_mul(self.quantity)
    }

    #[must_use]
    pub fn currency(&self) -> &str {
        data::text(&self.product, "currency")
    }

    #[must_use]
    pub fn stock(&self) -> i64 {
        data::int(&self.product, "stock")
    }

    /// What the cart and checkout templates read: `product`, `quantity`, `line_cents`.
    #[must_use]
    pub fn to_view(&self) -> Value {
        json!({"product": self.product, "quantity": self.quantity, "line_cents": self.line_cents()})
    }
}

/// The order total: the sum of the lines.
#[must_use]
pub fn total(items: &[CartItem]) -> i64 {
    items
        .iter()
        .map(CartItem::line_cents)
        .fold(0, i64::saturating_add)
}

/// The cart's currency (all lines share one, see [`problem`]).
#[must_use]
pub fn currency(items: &[CartItem]) -> &str {
    items.first().map_or(DEFAULT_CURRENCY, CartItem::currency)
}

/// Why a cart cannot be ordered as it is: mixed currencies or more than is in stock.
/// `None` means every line fits in stock, so the order never takes stock below zero.
#[must_use]
pub fn problem(items: &[CartItem]) -> Option<String> {
    if let Some(first) = items.first().map(CartItem::currency)
        && items.iter().any(|item| item.currency() != first)
    {
        return Some(
            "Products in different currencies cannot be ordered together. Please order them separately."
                .into(),
        );
    }
    for item in items {
        let stock = item.stock();
        if item.quantity > stock {
            let name = match data::text(&item.product, "name") {
                "" => "A product",
                name => name,
            };
            return Some(if stock > 0 {
                format!("Only {stock} of \u{201c}{name}\u{201d} left. Please update your cart.")
            } else {
                format!("\u{201c}{name}\u{201d} is out of stock. Please remove it from your cart.")
            });
        }
    }
    None
}

/// Cart lines joined with active products; lines whose product is gone or inactive drop out.
pub async fn load(lines: &[CartLine]) -> laravel::Result<Vec<CartItem>> {
    let mut items = Vec::new();
    for line in lines {
        let Some(product) = data::find_by("products", "id", &line.product_id).await? else {
            continue;
        };
        if data::text(&product, "status") != "active" {
            continue;
        }
        items.push(CartItem {
            product,
            quantity: line.quantity,
        });
    }
    Ok(items)
}

/// Check the cart and write the order. Run it inside `db::transaction`. `Ok(Err(message))`
/// means nothing was written and the customer should fix the cart; if a concurrent order took
/// the stock after the check, this fails (409) and the transaction rolls everything back.
pub async fn place_order(
    lines: &[CartLine],
    id: &str,
    number: &str,
    input: &CheckoutInput,
) -> laravel::Result<Result<(), String>> {
    let items = load(lines).await?;
    if items.is_empty() {
        return Ok(Err("Your cart is empty.".into()));
    }
    if let Some(problem) = problem(&items) {
        return Ok(Err(problem));
    }
    data::insert(
        "orders",
        json!({
            "id": id, "number": number, "customer_name": input.customer_name.trim(), "email": input.email.trim().to_lowercase(),
            "phone": input.phone, "address": input.address.trim(), "note": input.note,
            "status": "new", "total_cents": total(&items), "currency": currency(&items),
        }),
    )
    .await?;
    for item in &items {
        let product_id = data::text(&item.product, "id").to_owned();
        data::insert(
            "order_items",
            json!({"order_id": id, "product_id": product_id, "name": item.product["name"], "unit_price_cents": item.unit_cents(), "quantity": item.quantity}),
        )
        .await?;
        // `stock = stock - n` only where enough is left, so a concurrent order cannot oversell.
        let updated = db::table("products")
            .filter(col("id").eq(product_id) & col("stock").ge(item.quantity))
            .decrement("stock", item.quantity)
            .await?;
        if updated != 1 {
            return Err(laravel::abort_with(
                409,
                "Another order just took the last items. Please review your cart and try again.",
            ));
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn item(price: i64, quantity: i64, stock: i64, currency: &str) -> CartItem {
        let Value::Object(product) = json!({
            "id": "p", "name": "Thing", "price_cents": price, "stock": stock, "currency": currency,
        }) else {
            unreachable!()
        };
        CartItem { product, quantity }
    }

    fn items() -> impl Strategy<Value = Vec<CartItem>> {
        prop::collection::vec(
            (
                0..1_000_000i64,
                1..=99i64,
                0..200i64,
                prop::sample::select(vec!["USD", "EUR"]),
            ),
            0..8,
        )
        .prop_map(|lines| {
            lines
                .into_iter()
                .map(|(price, quantity, stock, currency)| item(price, quantity, stock, currency))
                .collect()
        })
    }

    proptest! {
        /// The order total is exactly the sum of price × quantity of its lines.
        #[test]
        fn total_is_the_sum_of_the_lines(items in items()) {
            let expected: i64 = items.iter().map(|i| i.unit_cents() * i.quantity).sum();
            prop_assert_eq!(total(&items), expected);
        }

        /// A cart that passes the check never takes stock below zero and has one currency.
        #[test]
        fn accepted_carts_keep_stock_non_negative(items in items()) {
            if problem(&items).is_none() {
                for item in &items {
                    prop_assert!(item.stock() - item.quantity >= 0);
                    prop_assert_eq!(item.currency(), currency(&items));
                }
            }
        }

        /// Asking for more than is in stock is always refused.
        #[test]
        fn more_than_stock_is_refused(stock in 0..50i64, extra in 1..50i64) {
            let cart = [item(100, stock + extra, stock, "USD")];
            prop_assert!(problem(&cart).is_some());
        }
    }

    #[test]
    fn mixed_currencies_are_refused() {
        let cart = [item(100, 1, 5, "USD"), item(100, 1, 5, "EUR")];
        assert!(problem(&cart).is_some_and(|p| p.contains("currencies")));
        assert_eq!(currency(&[]), DEFAULT_CURRENCY);
    }
}
