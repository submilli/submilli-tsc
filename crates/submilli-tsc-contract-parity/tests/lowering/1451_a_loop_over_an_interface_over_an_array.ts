// result: 6 3
// An array at an interface whose base is an array type (INT-446's review),
// iterated by a `for…of` and spread. The back end calls the loop's `iterator`
// through the interface, which an array does not dispatch by (I-1707).
interface Tagged extends Array<number> {
  tag?: string;
}
function total(xs: Tagged): number {
  let sum = 0;
  for (const x of xs) {
    sum += x;
  }
  return sum;
}
function main(): string {
  const xs: Tagged = [3, 1, 2];
  return `${total(xs)} ${[...xs].length}`;
}
