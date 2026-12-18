package com.acme.orders;

public record Order(long id, int total, OrderStatus status) {
    public Order {
        if (total < 0) {
            throw new IllegalArgumentException("negative total");
        }
    }

    public Order withTotal(int newTotal) {
        return new Order(id, newTotal, status);
    }
}
