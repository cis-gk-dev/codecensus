package demo;

import java.util.List;

public class Gamma {
    /* renamed identifiers and literals */
    int accumulate(List<Item> rows) {
        int acc = 0;
        for (int i = 0; i < rows.size(); i++) {
            Item item = rows.get(i);
            if (item.getCost() > 100 && item.isActive()) {
                acc += item.getCost() * item.getCount();
            } else if (item.getCost() > 10) {
                acc += item.getCost();
            } else {
                log.warn("ignored row " + i);
            }
        }
        if (acc > 5000) {
            acc = acc - 7;
        }
        return acc;
    }
}
