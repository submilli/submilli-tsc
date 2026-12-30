// result: 0
// An interface whose base is an array type (INT-036): it inherits
// `Array#flat`, whose `this` parameter is no parameter of the contract's
// method, and a value of it is an array. A call of a method inherited from
// the array makes a module that does not load until SUB-2390 (row
// `array-base`; the ledger holds this script to that failure).
interface Tagged extends Array<number> {
  tag?: string;
}
interface Fixed extends ReadonlyArray<string> {}
function total(xs: Tagged): number {
  let sum = 0;
  let i = 0;
  while (i < xs.length) {
    sum = sum + xs[i];
    i = i + 1;
  }
  return sum;
}
function first(xs: Fixed): string {
  return xs[0];
}
function main(): number {
  const xs: Tagged = [1, 2, 3];
  if (total(xs) !== 6) { return 1; }
  if (xs.map((x) => x * 2).join(",") !== "2,4,6") { return 2; }
  if (xs.flat().length !== 3) { return 3; }
  const fixed: Fixed = ["a", "b"];
  if (first(fixed) !== "a") { return 4; }
  return 0;
}
