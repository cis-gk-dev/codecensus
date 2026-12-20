use shop_core::cart::Cart;
use shop_core::Money;

#[tokio::test]
async fn a_cart_totals_after_adding() {
    let mut cart = Cart::new();
    cart.add("pen", Money::new(150));
    assert_eq!(cart.total().cents, 150);
}

#[test]
fn an_empty_cart_has_no_total() {
    assert_eq!(Cart::new().total().cents, 0);
}
