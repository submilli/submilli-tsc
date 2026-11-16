// result: 0
// A write of a built-in array's method (INT-030): the array's own
// property, which a later call calls in JavaScript.
function fake(n: number): number {
  return 99;
}
function main(): number {
  const xs = [1, 2];
  xs.push = fake;
  if (xs.push(3) !== 99) return 1;
  if (xs.length !== 2) return 2;
  return 0;
}
