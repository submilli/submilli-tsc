// result: 2|3|2
// A `for…of` over an intersection of more than one part that iterates
// (INT-072, D-455): the value is one object, iterated by its own iterator,
// as JavaScript iterates it. The value is of both parts: `submilli` mode
// checks the cast at run time (O-40), which an array of strings cast to
// `number[] & string[]` fails.
function both(): number {
  const xs = [1, 2] as unknown as number[] & (number | string)[];
  let n = 0;
  for (const x of xs) n++;
  return n;
}
function narrowed<T extends number[] | { a: 1 }>(o: T): number {
  let n = 0;
  if (Array.isArray(o)) for (const x of o) n += 1;
  return n;
}
function main(): string {
  return [both(), narrowed([1, 2, 3]), narrowed([4, 5]) + narrowed({ a: 1 })].join("|");
}
