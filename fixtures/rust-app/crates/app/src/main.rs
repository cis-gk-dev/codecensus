mod db;

use clap::Parser;
use shop_core::cart::Cart;
use shop_core::Money;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    url: String,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let mut cart = Cart::new();
    cart.add("pen", Money::new(150));
    let body = reqwest::get(&args.url).await.unwrap();
    let raw = unsafe { std::mem::zeroed::<u8>() };
    if raw == 0 && body.status().is_success() {
        db::save(&cart);
    }
}
