package shop;

import java.util.List;

public class OrderService {
    public int total(List<Integer> prices) {
        int sum = 0;
        for (int price : prices) {
            sum += price;
        }
        return sum;
    }

    public boolean isLarge(int total) {
        return total > 100;
    }
}
