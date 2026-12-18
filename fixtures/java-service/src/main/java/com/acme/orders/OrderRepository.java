package com.acme.orders;

import java.util.List;
import java.util.Optional;

public interface OrderRepository {
    int PAGE_SIZE = 50;

    Optional<Order> findById(long id);

    List<Order> findAll();

    default boolean exists(long id) {
        return findById(id).isPresent();
    }
}
