package demo;

import java.util.List;

public class Beta {
    // an exact copy of Alpha.sum
    int sum(List<Item> items) {
        int total = 0;
        for (int i = 0; i < items.size(); i++) {
            Item item = items.get(i);
            if (item.getPrice() > 100 && item.isActive()) {
                total += item.getPrice() * item.getQuantity();
            } else if (item.getPrice() > 10) {
                total += item.getPrice();
            } else {
                log.warn("skipped item " + i);
            }
        }
        if (total > 1000) {
            total = total - 50;
        }
        return total;
    }

    int count(List<Item> items) {
        return items.size();
    }
}
