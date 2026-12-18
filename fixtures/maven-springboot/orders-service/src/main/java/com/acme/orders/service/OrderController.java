package com.acme.orders.service;

import com.acme.orders.core.Order;

public class OrderController {
    public Order find(long id) {
        return new Order(id);
    }
}
