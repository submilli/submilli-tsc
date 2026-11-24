// result: 0
// Optional chains of a value of a type parameter whose bound holds
// `undefined` or `null`, of a union of function types, of a function
// whose result is `unknown`, of an alias of a nullable union, and of an
// element read of a value TypeScript types as only `undefined` (INT-062).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function size<T extends string | undefined>(x: T): number | undefined {
  return x?.length;
}
interface Item {
  p: number;
}
function field<T extends Item | null>(x: T): number | undefined {
  return x?.p;
}
type MaybeItem = Item | null | undefined;
function viaAlias(x: MaybeItem): number | undefined {
  return x?.p;
}
function call(f: ((n: number) => number) | ((n: number) => string) | undefined, n: number): number | string | undefined {
  return f?.(n);
}
function main(): number {
  check(size("abc") === 3, 1);
  check(size(undefined) === undefined, 2);
  check(field({ p: 4 }) === 4, 3);
  check(field(null) === undefined, 4);
  check(call((n: number): number => n + 1, 1) === 2, 5);
  check(call((n: number): string => "s" + n, 2) === "s2", 6);
  check(call(undefined, 3) === undefined, 7);
  let none: number[] | undefined = undefined;
  check(none?.[0] === undefined, 8);
  // A call whose result is `unknown`, which holds the chain's `undefined`.
  const g = ((): unknown => "u") as (() => unknown) | undefined;
  check(String(g?.()) === "u", 9);
  // A value of an alias of a union with `null` and `undefined`.
  check(viaAlias({ p: 5 }) === 5 && viaAlias(null) === undefined && viaAlias(undefined) === undefined, 10);
  return failed;
}
