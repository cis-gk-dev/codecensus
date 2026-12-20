package shop

import io.mockk.mockk
import kotlin.test.Test
import kotlin.test.assertEquals
import shop.data.Cart
import shop.data.NoOffer
import shop.data.Prices

class CartTest {
    private val prices = mockk<Prices>()

    @Test
    fun emptyCartCostsNothing() {
        assertEquals(0, Cart(prices).total(NoOffer))
    }
}
