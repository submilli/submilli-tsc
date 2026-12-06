import { makeCounter, madeCount } from "./counter";

export { makeCounter, madeCount };

export function applyTwice(f: (n: number) => number, n: number): number {
  return f(f(n));
}

export function addThenCount(n: number): number {
  const next = makeCounter(n);
  next();
  return next() + madeCount();
}
