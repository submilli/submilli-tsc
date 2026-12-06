let made: number = 0;

export function makeCounter(step: number): () => number {
  made = made + 1;
  let count = 0;
  return () => {
    count = count + step;
    return count;
  };
}

export function madeCount(): number {
  return made;
}
