// result: 334720|00100300|7
// A field of an intersection of function types that the program writes,
// called off a value of a union, with no one of the types that has the
// call: the function takes the value as its `this` (an array's `push`),
// with and without a spread (INT-125, D-1398).
interface Pushing {
  push(...x: number[]): number;
  q: 1;
}
type Overloaded = { push: ((...x: number[]) => number) & ((x: number, y: number) => number) };

function all(of: Overloaded | Pushing): string {
  return `${of.push(5, 6)}${of.push()}${of.push(1)}${of.push(1, 2, 3)}`;
}

function spread(of: Overloaded | Pushing, more: number[]): number {
  return of.push(...more);
}

function main(): string {
  const array: number[] = [1];
  const counts: Overloaded = { push: (...x: number[]): number => (x.length % 2) * 100 * x.length };
  return `${all(array)}20|${all(counts)}|${spread([1, 2], [3, 4, 5, 6, 7])}`;
}
