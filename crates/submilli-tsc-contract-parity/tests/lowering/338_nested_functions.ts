// result: 0
// Nested functions (INT-021): one called before its declaration, one that
// reads a `const` of its block, two that call each other, one that calls
// itself, one in a loop's body (a closure per pass), one inside another,
// and one read as a value.
function main(): number {
  if (early() !== 1) return 1;
  function early(): number {
    return 1;
  }
  const base = 10;
  function add(x: number): number {
    return x + base;
  }
  if (add(2) !== 12) return 2;
  function isEven(n: number): boolean {
    return n === 0 ? true : isOdd(n - 1);
  }
  function isOdd(n: number): boolean {
    return n === 0 ? false : isEven(n - 1);
  }
  if (!isEven(10) || isEven(7)) return 3;
  function fact(n: number): number {
    return n <= 1 ? 1 : n * fact(n - 1);
  }
  if (fact(5) !== 120) return 4;
  const fs: (() => number)[] = [];
  let i = 0;
  while (i < 3) {
    const j = i;
    function get(): number {
      return j * 2;
    }
    fs.push(get);
    i = i + 1;
  }
  if (fs[0]() !== 0 || fs[1]() !== 2 || fs[2]() !== 4) return 5;
  function outer(a: number): number {
    function inner(b: number): number {
      return a + b + base;
    }
    return inner(1);
  }
  if (outer(2) !== 13) return 6;
  const f = add;
  if (f(1) !== 11) return 7;
  let total = 0;
  function bump(): void {
    total = total + 1;
  }
  bump();
  bump();
  if (total !== 2) return 8;
  return 0;
}
