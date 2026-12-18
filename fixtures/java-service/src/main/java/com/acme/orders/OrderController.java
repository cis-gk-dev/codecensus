package com.acme.orders;

import java.util.List;
import java.util.stream.Collectors;

@RestController
@RequestMapping("/orders")
public class OrderController {
    private final OrderService service;

    public OrderController(OrderService service) {
        this.service = service;
    }

    @GetMapping("/{id}")
    public Order get(@PathVariable long id) {
        return service.find(id).orElseThrow(() -> new IllegalArgumentException("no order " + id));
    }

    @GetMapping
    public List<String> summaries() {
        return service.openOrders().stream()
                .filter(order -> order.total() > 100)
                .map(order -> service.describe(order.status()))
                .collect(Collectors.toList());
    }
}
