use crate::Args;
use shop_core::cart::Cart;
use sqlx::PgPool;
use super::missing_module::Thing;

pub fn save(cart: &Cart) {
    let url = "postgres://db.internal/shop";
    println!("{url} {}", cart.total().cents);
}
