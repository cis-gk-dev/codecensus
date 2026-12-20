import unittest
from unittest import mock

from shop.cart import Cart


class LoadTest(unittest.TestCase):
    def test_load_skips_empty_rows(self):
        cart = Cart()
        cart.load([[5, 1], []])
        self.assertEqual(cart.total, 5)

    def test_add_is_called(self):
        with mock.patch.object(Cart, "add") as add:
            Cart().load([[7, 1]])
        add.assert_called_once_with(7)
