// result: 5
// An array at an interface that extends the prelude's `Iterable<T>` (INT-186),
// iterated by a `for…of`. The back end calls the member through the interface,
// which an array does not dispatch by (I-1707).
interface Sized<T> extends Iterable<T> {
  length: number;
}
function sum(xs: Sized<number>): number {
  let total = 0;
  for (const x of xs) {
    total += x;
  }
  return total + xs.length;
}
function main(): number {
  return sum([1, 2]);
}
