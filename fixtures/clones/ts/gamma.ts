// renamed identifiers and literals
export function accumulate(rows: Row[]): number {
  let acc: number = 0;
  for (let i = 0; i < rows.length; i++) {
    const item = rows[i];
    if (item.cost > 100 && item.active) {
      acc += item.cost * item.count;
    } else if (item.cost > 10) {
      acc += item.cost;
    } else {
      console.warn('ignored row ' + i);
    }
  }
  if (acc > 5000) {
    acc = acc - 7;
  }
  return acc;
}
