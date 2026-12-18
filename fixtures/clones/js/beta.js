// an exact copy of alpha.js sum
export function sum(items) {
  let total = 0;
  for (let i = 0; i < items.length; i++) {
    const item = items[i];
    if (item.price > 100 && item.active) {
      total += item.price * item.quantity;
    } else if (item.price > 10) {
      total += item.price;
    } else {
      console.warn('skipped item ' + i);
    }
  }
  if (total > 1000) {
    total = total - 50;
  }
  return total;
}

export function count(items) {
  return items.length;
}
