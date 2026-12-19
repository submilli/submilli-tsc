// result: 3|7|0|1|2|["a",1]|3|[1,2,3]
// A rest parameter of a type parameter's type (INT-050): a call packs
// the tuple of its written arguments where TypeScript infers or the call
// writes a tuple, the array of them where an array (a spread of one).
function count<T extends unknown[]>(...args: T): number {
  return args.length;
}
function first<T extends [number, string]>(...args: T): number {
  return args[0];
}
function tail<T extends string[]>(head: number, ...rest: T): string {
  return head + "|" + rest.length;
}
// (PRF-020, D-933) the constraint is `readonly unknown[]`: the written
// mutable tuple `[string, number]` does not satisfy a mutable `unknown[]`.
function same<T extends readonly unknown[]>(...args: T): T {
  return args;
}
function numbers<T extends number[]>(...args: T): T {
  return args;
}
function main(): string {
  const xs: number[] = [1, 2, 3];
  return (
    count(1, "a", true) +
    "|" +
    first(7, "a") +
    "|" +
    count() +
    "|" +
    tail(1, "a", "b") +
    "|" +
    JSON.stringify(same<[string, number]>("a", 1)) +
    "|" +
    count(...xs) +
    "|" +
    JSON.stringify(numbers(1, 2, 3))
  );
}
