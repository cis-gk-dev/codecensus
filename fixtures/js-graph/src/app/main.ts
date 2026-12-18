import { Orders } from './orders';

export function start(orders: Orders, ...rest: unknown[]) {
  return [orders, rest];
}
