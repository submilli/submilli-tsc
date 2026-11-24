// result: 0
// Optional chains of INT-062's second review round: a chain of a value
// the back end widened (a map's value, a `find`'s result, an argument of
// an array's element) of an interface with an optional method reads the
// value as narrowed, as `x === undefined ? undefined : x.p` does; and a
// chain of a value of a recursive alias that holds `null` or `undefined`;
// and a chain of a value of `T[K]`, of `unknown`, of a conditional type
// or of `NoInfer<T>`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface O {
  p: number;
  om?(): string;
}
function field(x: O | undefined): number | undefined {
  return x?.p;
}
type List = { head: number; tail: List } | null;
function second(l: List): number | undefined {
  return l?.tail?.head;
}
type Json = string | Json[] | null;
function size(j: Json): number | undefined {
  return j?.length;
}
type Tree<V> = { v: V; left: Tree<V> } | undefined;
function leftValue<V>(t: Tree<V>): V | undefined {
  return t?.left?.v;
}
function readKey<T, K extends keyof T>(o: T, k: K): string | undefined {
  return o[k]?.toString();
}
function anyText(x: unknown): string | undefined {
  // @ts-ignore: TypeScript's TS18046, a value of `unknown` read
  return x?.toString();
}
function noNull<T>(x: Exclude<T, null> | undefined): string | undefined {
  return x?.toString();
}
type Defined<T> = T extends undefined ? never : T;
function defined<T>(x: Defined<T> | null): string | undefined {
  return x?.toString();
}
function noInfer<T>(x: NoInfer<T> | undefined): string | undefined {
  return x?.toString();
}
function bare<T>(x: Exclude<T, null>): string | undefined {
  return x?.toString();
}
function main(): number {
  const m = new Map<string, O>([["a", { p: 1 }]]);
  check(m.get("a")?.p === 1 && m.get("b")?.p === undefined, 1);
  const xs: O[] = [{ p: 2 }];
  check(xs.find((o: O): boolean => o.p === 2)?.p === 2, 2);
  const ys: (O | undefined)[] = [{ p: 3 }, undefined];
  check(field(ys[0]) === 3 && field(ys[1]) === undefined, 3);
  check(second({ head: 1, tail: { head: 2, tail: null } }) === 2, 4);
  check(second(null) === undefined && second({ head: 1, tail: null }) === undefined, 5);
  check(size("abc") === 3 && size(["a", ["b"]]) === 2 && size(null) === undefined, 6);
  check(leftValue<number>({ v: 1, left: { v: 2, left: undefined } }) === 2, 7);
  check(leftValue<number>(undefined) === undefined, 8);
  // A value of `T[K]`, which may be `undefined` or `null` though its type
  // names neither: tested by the checker's facts of it.
  const pair = { a: 1, b: undefined as number | undefined, c: null as number | null };
  check(readKey(pair, "a") === "1" && readKey(pair, "b") === undefined && readKey(pair, "c") === undefined, 9);
  // A value of `unknown`, viewed as `{}` where the chain finds it.
  check(anyText(5) === "5" && anyText(undefined) === undefined && anyText(null) === undefined, 10);
  // Values of conditional types and of `NoInfer<T>`, viewed as `X & {}`.
  check(noNull<number>(4) === "4" && noNull<number>(undefined) === undefined, 11);
  check(defined<string>("d") === "d" && defined<string>(null) === undefined, 12);
  check(noInfer<number>(6) === "6" && noInfer<number>(undefined) === undefined, 13);
  check(bare<number | undefined>(7) === "7" && bare<number | undefined>(undefined) === undefined, 14);
  return failed;
}
