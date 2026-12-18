import { useState } from 'react';

export function Counter({ start = 0 }) {
  const [count, setCount] = useState(start);
  return (
    <button onClick={() => setCount(count + 1)}>
      clicked {count}
    </button>
  );
}
