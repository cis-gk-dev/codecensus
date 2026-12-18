package com.acme.orders;

public enum OrderStatus {
    OPEN,
    SHIPPED,
    CANCELLED;

    public boolean isFinal() {
        return this != OPEN;
    }
}
