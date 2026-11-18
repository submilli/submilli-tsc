// result: 0
// Nested functions that call themselves and write a captured `let`,
// three inside one another, and one that reads a `let` declared after it,
// called after the `let` (INT-021).
function walk(depth: number): number {
  let visits = 0;
  function go(d: number): void {
    visits = visits + 1;
    if (d > 0) {
      go(d - 1);
      go(d - 1);
    }
  }
  go(depth);
  return visits;
}
function outer(): number {
  let v = 1;
  function a(): number {
    function b(): number {
      function c(): number {
        v = v + 1;
        return v;
      }
      return c() + c();
    }
    return b();
  }
  return a() + v;
}
function later(): number {
  function read(): number {
    return n;
  }
  let n = 1;
  n = n + 1;
  const first = read();
  n = 10;
  return first + read();
}
function main(): number {
  if (walk(3) !== 15) return 1;
  if (outer() !== 2 + 3 + 3) return 2;
  if (later() !== 12) return 3;
  return 0;
}
