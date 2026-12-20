package shop.ui

import androidx.compose.runtime.Composable
import shop.data.Cart
import shop.data.NoOffer

@Composable
fun Total(cart: Cart) {
    val value = cart.total(NoOffer)
    println(value)
}
