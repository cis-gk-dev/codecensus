import { useCallback, useEffect, useMemo, useState } from 'react';
import type { Order } from './types';

interface Props<T extends Order> {
  orders: T[];
  onSelect?: (order: T) => void;
}

export function OrderTable<T extends Order>({ orders, onSelect }: Props<T>) {
  const [filter, setFilter] = useState<string>('');
  const [selected, setSelected] = useState<T | null>(null);

  useEffect(() => {
    if (selected && onSelect) {
      onSelect(selected);
    }
  }, [selected, onSelect]);

  const visible = useMemo(
    () => orders.filter((o) => filter === '' || o.status === filter),
    [orders, filter],
  );

  const handleClick = useCallback((order: T) => {
    setSelected(order);
  }, []);

  if (visible.length === 0) {
    return <p>No orders</p>;
  }

  return (
    <table>
      <tbody>
        {visible.map((o) => (
          <tr key={o.id} onClick={() => handleClick(o)}>
            <td>{o.id}</td>
            <td>{o.total > 1000 ? 'large' : 'small'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export const useToggle = (initial = false): [boolean, () => void] => {
  const [on, setOn] = useState(initial);
  return [on, () => setOn((v) => !v)];
};
