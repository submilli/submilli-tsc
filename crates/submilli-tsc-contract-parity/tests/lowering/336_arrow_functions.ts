// result: 0
// Arrow functions (INT-021): expression and block bodies, captured `const`s
// and a captured `let` that the closure and its frame both write, a closure
// that returns a closure, and one called where it is written.
function counter(): () => number {
  let count = 0;
  return () => {
    count = count + 1;
    return count;
  };
}
function adder(a: number): (b: number) => number {
  return (b) => a + b;
}
function main(): number {
  const base = 10;
  const add = (x: number): number => x + base;
  if (add(1) !== 11) return 1;
  let total = 0;
  const bump = (by: number): void => {
    total = total + by;
  };
  bump(2);
  bump(3);
  if (total !== 5) return 2;
  total = 7;
  bump(1);
  if (total !== 8) return 3;
  const next = counter();
  const other = counter();
  if (next() !== 1 || next() !== 2 || other() !== 1) return 4;
  if (adder(2)(3) !== 5) return 5;
  if ((() => 6)() !== 6) return 6;
  const twice = (f: (n: number) => number): ((n: number) => number) => (n) => f(f(n));
  if (twice(adder(3))(1) !== 7) return 7;
  const none = (): void => {};
  if (none() !== undefined) return 8;
  const text = (s: string): string => `${s}!`;
  if (text("a") !== "a!") return 9;
  return 0;
}
