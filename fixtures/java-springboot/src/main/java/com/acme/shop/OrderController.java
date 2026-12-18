package com.acme.shop;

import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

@RestController
@RequestMapping("/orders")
public class OrderController {
    @Autowired private OrderService service;

    @GetMapping("/{id}")
    public Order get() { return null; }

    @PostMapping
    @ShopRateLimited(perMinute = 10)
    public Order create() { return null; }
}
