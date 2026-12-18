import { useCallback, useRef } from 'react';

export function useOrderTotals(rows: unknown[]): number {
  const last = useRef(0);
  const total = useCallback(() => rows.length, [rows]);
  last.current = total();
  return last.current;
}
