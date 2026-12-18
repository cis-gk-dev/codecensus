package com.acme.orders;

import java.util.List;

public interface OrderRepository {
    List<Order> findAll();
}
