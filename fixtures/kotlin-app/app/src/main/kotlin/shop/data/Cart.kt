package shop.data

import io.ktor.client.HttpClient
import kotlinx.coroutines.delay

data class Item(val name: String, val price: Int)

sealed interface Offer

object NoOffer : Offer

class Percent(val amount: Int) : Offer

interface Prices {
    suspend fun lookup(name: String): Int
}

class Cart(private val prices: Prices) {
    private val items = mutableListOf<Item>()

    suspend fun add(name: String) {
        delay(1)
        items.add(Item(name, prices.lookup(name)))
    }

    fun total(offer: Offer): Int {
        var sum = 0
        for (item in items) {
            if (item.price > 0 && item.name.isNotEmpty()) {
                sum += item.price
            } else if (item.price < 0) {
                continue
            }
        }
        return when (offer) {
            is Percent -> sum - sum * offer.amount / 100
            NoOffer -> sum
        }
    }
}

fun String.shout(): String = uppercase() + "!"

fun client(): HttpClient = HttpClient()
