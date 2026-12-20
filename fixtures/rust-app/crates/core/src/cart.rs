use crate::Money;
use super::money;

pub struct Cart {
    lines: Vec<(String, Money)>,
}

impl Cart {
    pub fn new() -> Self {
        Cart { lines: Vec::new() }
    }

    pub fn add(&mut self, name: &str, price: Money) -> bool {
        if name.is_empty() {
            return false;
        }
        self.lines.push((name.to_string(), price));
        true
    }

    pub fn total(&self) -> Money {
        let mut total = Money::new(0);
        for (name, price) in &self.lines {
            if !name.is_empty() && price.cents > 0 {
                total = total.add(*price);
            }
        }
        total
    }

    pub fn first(&self) -> &(String, Money) {
        self.lines.first().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_name_is_rejected() {
        let mut cart = Cart::new();
        assert!(!cart.add("", Money::new(5)));
        assert_eq!(cart.total(), Money::new(0));
    }

    #[test]
    fn totals_the_lines() {
        let mut cart = Cart::new();
        cart.add("pen", Money::new(150));
        cart.add("ink", Money::new(250));
        assert_eq!(cart.total().cents, 400);
        insta::assert_snapshot!(cart.total().cents.to_string());
    }
}
