package shop;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;

class OrderServiceTest {
    private final OrderService service = new OrderService();

    @Test
    void sumsPrices() {
        assertEquals(6, service.total(List.of(1, 2, 3)));
    }

    @ParameterizedTest
    @ValueSource(ints = {101, 500})
    void largeOrders(int total) {
        assertTrue(service.isLarge(total));
    }

    @Test
    void smallOrders() {
        assertFalse(service.isLarge(5));
    }

    @Test
    void rejectsNull() {
        assertThrows(NullPointerException.class, () -> service.total(null));
    }

    @Test
    void mocksTheService() {
        OrderService mocked = mock(OrderService.class);
        when(mocked.total(List.of())).thenReturn(0);
        assertEquals(0, mocked.total(List.of()));
    }

    // @Test void notATest() {}
}
