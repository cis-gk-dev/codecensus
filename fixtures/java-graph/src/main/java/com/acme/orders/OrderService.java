package com.acme.orders;

import com.acme.common.*;
import java.util.List;
import org.springframework.beans.factory.annotation.Autowired;

public class OrderService extends BaseService implements Auditable, Archivable {
    @Autowired
    private OrderRepository repository;

    public List<Order> all() {
        return repository.findAll();
    }
}
