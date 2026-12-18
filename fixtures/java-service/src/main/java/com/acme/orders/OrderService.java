package com.acme.orders;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

@Service
public class OrderService {
    private final OrderRepository repository;
    private int processed, failed;

    public OrderService(OrderRepository repository) {
        this.repository = repository;
    }

    /** Finds one order. */
    public Optional<Order> find(long id) {
        return repository.findById(id);
    }

    public List<Order> openOrders() {
        List<Order> open = new ArrayList<>();
        repository.findAll().forEach(order -> {
            if (order.status() == OrderStatus.OPEN && order.total() > 0) {
                open.add(order);
            }
        });
        return open;
    }

    public int price(Order order, int quantity) {
        int base = order.total();
        return quantity > 10 ? base * quantity / 2 : base * quantity;
    }

    public String describe(OrderStatus status) {
        switch (status) {
            case OPEN:
                return "open";
            case SHIPPED:
                return "shipped";
            default:
                return "other";
        }
    }

    public int reconcile(List<Order> orders, List<Order> ledger, boolean strict) {
        int matched = 0;
        outer:
        for (Order order : orders) {
            for (Order entry : ledger) {
                if (order.id() == entry.id()) {
                    if (strict && order.total() != entry.total()) {
                        failed++;
                        continue outer;
                    } else if (order.status() == OrderStatus.CANCELLED) {
                        break outer;
                    }
                    try {
                        matched += audit(order, entry);
                    } catch (IllegalStateException e) {
                        failed++;
                    }
                }
            }
        }
        processed += matched;
        return matched;
    }

    private int audit(Order order, Order entry) {
        if (order.total() <= 0) {
            return 0;
        }
        return order.total() == entry.total() ? 1 : audit(order, entry.withTotal(order.total()));
    }

    public Runnable reporter() {
        return new Runnable() {
            @Override
            public void run() {
                if (failed > 0 && processed > 0) {
                    System.out.println("failures: " + failed);
                }
            }
        };
    }
}
