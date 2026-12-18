import { useEffect, useMemo, useState } from 'react';
import { useSelector } from 'react-redux';
import { useOrderTotals } from './useOrderTotals';

export function Counter() {
  const [count, setCount] = useState(0);
  const rows = useSelector((s: any) => s);
  const totals = useOrderTotals(rows);
  const label = useMemo(() => `Orders: ${totals}`, [totals]);
  useEffect(() => {
    document.title = label;
  }, [label]);
  return <button onClick={() => setCount(count + 1)}>{label}</button>;
}
