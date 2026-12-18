'use strict';

const express = require('express');
const { loadOrders } = require('./orders');

const app = express();

function validate(order, strict) {
  if (!order || !order.id) {
    return false;
  }
  if (strict && order.total < 0) {
    return false;
  } else if (order.items && order.items.length > 100) {
    return false;
  }
  return true;
}

app.get('/orders', async (req, res) => {
  const orders = await loadOrders();
  const open = orders.filter((o) => o.status === 'open' && o.total > 0);
  if (open.length === 0) {
    res.status(204).end();
    return;
  }
  res.json(open);
});

app.post('/orders', (req, res) => {
  const ok = validate(req.body, req.query.strict === '1');
  res.status(ok ? 201 : 400).end();
});

const total = (orders) => orders.reduce((sum, o) => sum + o.total, 0);

function retry(fn, attempts) {
  for (let i = 0; i < attempts; i++) {
    try {
      return fn();
    } catch (err) {
      if (i === attempts - 1) {
        throw err;
      }
    }
  }
}

module.exports = { app, validate, total, retry };
