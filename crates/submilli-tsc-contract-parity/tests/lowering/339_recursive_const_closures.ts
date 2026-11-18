// result: 0
// A local `const` whose initializer is the closure that reads it (INT-021):
// the closure's own name in its body, read by the closure and by a closure
// inside it; a `const` annotated with an alias of the closure's type too.
type Countdown = (n: number) => number;
function main(): number {
  const fact = (n: number): number => (n <= 1 ? 1 : n * fact(n - 1));
  if (fact(5) !== 120) return 1;
  const fib = function (n: number): number {
    return n < 2 ? n : fib(n - 1) + fib(n - 2);
  };
  if (fib(10) !== 55) return 2;
  const walk = (n: number): number => {
    const step = (): number => (n === 0 ? 0 : 1 + walk(n - 1));
    return step();
  };
  if (walk(4) !== 4) return 3;
  const paren = ((n: number): number => (n === 0 ? 7 : paren(n - 1)));
  if (paren(3) !== 7) return 4;
  const down: Countdown = (n: number): number => (n === 0 ? 9 : down(n - 1));
  if (down(3) !== 9) return 5;
  return 0;
}
