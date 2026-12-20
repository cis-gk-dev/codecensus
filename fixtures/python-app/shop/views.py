import json

import requests
from django.http import JsonResponse

from .cart import Cart
from . import tasks


async def checkout(request):
    cart = Cart()
    cart.add(100)
    body = await fetch(request)
    return JsonResponse({"total": cart.total, "body": body})


@tasks.notify.delay
def fetch(request):
    return requests.get("https://shop.example.com/api/items").text
