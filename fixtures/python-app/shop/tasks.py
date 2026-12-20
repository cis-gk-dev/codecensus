import pandas as pd
from celery import Celery
from sqlalchemy import create_engine

from shop.cart import Cart

app = Celery("shop")
engine = create_engine("postgresql://shop@db.example.com/shop")


@app.task
def notify(path):
    with open(path) as handle:
        frame = pd.read_csv(handle)
    return len(frame) if Cart().total > 0 else 0
