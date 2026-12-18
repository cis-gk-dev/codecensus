export enum Status {
  Open = 'open',
  Shipped = 'shipped',
  Cancelled = 'cancelled',
}

export interface Order {
  id: number;
  total: number;
  status: Status;
  note?: string;
}

export interface Repository<T, K extends keyof T> {
  find(id: T[K]): Promise<T | undefined>;
  all(): Promise<T[]>;
  readonly name: string;
}

export type Summary = Pick<Order, 'id' | 'total'>;

export abstract class Cache<K, V> {
  private readonly store = new Map<K, V>();

  abstract load(key: K): V;

  get(key: K): V {
    if (!this.store.has(key)) {
      this.store.set(key, this.load(key));
    }
    return this.store.get(key) as V;
  }
}

export function groupBy<T, K extends string | number>(
  items: T[],
  key: (item: T) => K,
): Map<K, T[]> {
  const groups = new Map<K, T[]>();
  for (const item of items) {
    const k = key(item);
    const bucket = groups.get(k);
    if (bucket) {
      bucket.push(item);
    } else {
      groups.set(k, [item]);
    }
  }
  return groups;
}

export function describe(status: Status): string;
export function describe(status: number): string;
export function describe(status: Status | number): string {
  switch (status) {
    case Status.Open:
      return 'open';
    case Status.Shipped:
      return 'shipped';
    default:
      return 'other';
  }
}
