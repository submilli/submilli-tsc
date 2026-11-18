// result: 0
// Nested functions declared after the `return` that calls them (INT-021):
// each is bound and created when its block starts, as JavaScript's are.
function f(n: number): number {
  return twice(n) + base();
  function twice(k: number): number {
    return k * 2;
  }
  function base(): number {
    return 1;
  }
}
function main(): number {
  return f(2) === 5 ? 0 : 1;
}
