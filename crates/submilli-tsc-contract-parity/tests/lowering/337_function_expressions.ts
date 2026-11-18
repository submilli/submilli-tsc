// result: 0
// Function expressions (INT-021): one of no name, one that calls itself by
// its own name, one whose name a parameter shadows, and one called where
// it is written.
function main(): number {
  const twice = function (x: number): number {
    return x * 2;
  };
  if (twice(3) !== 6) return 1;
  const fact = function go(n: number): number {
    return n <= 1 ? 1 : n * go(n - 1);
  };
  if (fact(5) !== 120) return 2;
  const shadow = function self(self: number): number {
    return self + 1;
  };
  if (shadow(1) !== 2) return 3;
  const r = (function (a: number, b: number): number {
    return a - b;
  })(5, 2);
  if (r !== 3) return 4;
  let calls = 0;
  const count = function down(n: number): void {
    calls = calls + 1;
    if (n > 0) {
      down(n - 1);
    }
  };
  count(3);
  if (calls !== 4) return 5;
  return 0;
}
