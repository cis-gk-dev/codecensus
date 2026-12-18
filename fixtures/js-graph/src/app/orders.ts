import { Base, IOrders } from './base';
import * as main from './main';
import type { Config } from '../missing/config';

export class Orders extends Base implements IOrders {
  all() {
    return [main.start.name];
  }
}

export class Failure extends Error {}
