import pytest

from shop.cart import Cart


def test_adds_a_line():
    cart = Cart()
    cart.add(100)
    assert cart.total == 100


def test_rejects_a_negative_amount():
    with pytest.raises(ValueError):
        Cart().add(-1)
