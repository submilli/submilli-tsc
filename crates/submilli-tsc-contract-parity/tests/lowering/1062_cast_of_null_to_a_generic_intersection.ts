// result: 2|3
// A checked cast of `null` to `T & {}` throws a `TypeError` a program
// catches (O-40; row `cast-generic-intersection-null`, SUB-2465, I-306: the
// run stopped with an uncatchable trap until `e319ffe7`, INT-150's re-pin),
// and passes for a value.
function nn<T>(x: T): T & {} {
  return x as T & {};
}
function test(x: number | null): number {
  try {
    nn<number | null>(x);
    return 3;
  } catch {
    return 2;
  }
}
function main(): string {
  return [test(null), test(1)].join("|");
}
