// result: 0
// A type parameter that nested instances of a variadic alias spread, and
// one a class's instance spreads, at tuples of fixed elements; a rest
// parameter written through an alias (INT-126, I-589, I-590, D-1350).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

type Any = readonly unknown[];
type W<U extends Any> = [0, ...U];
type Mark<U extends Any> = [...U, "end"];
type Named<U extends Any> = readonly [string, ...U];

function size<U extends Any>(t: W<W<U>>): number {
  return t.length;
}

function mixed<U extends Any>(t: Mark<W<U>>): string {
  return t.map((x) => String(x)).join("");
}

function rest<U extends Any>(...a: Named<U>): string {
  return a[0] + a.length;
}

class Box<U extends Any> {
  count(...a: [string, ...U]): number {
    return a.length;
  }
}

function boxed<V extends Any>(b: Box<[number, ...V]>, ...v: V): number {
  return b.count("a", 1, ...v);
}

function main(): number {
  check(size<[]>([0, 0]) === 2, 1);
  check(size<[number]>([0, 0, 3]) === 3, 2);
  check(mixed<[string]>([0, "a", "end"]) === "0aend", 3);
  check(rest<[number]>("r", 1) === "r2", 4);
  const xs: number[] = [1, 2];
  check(rest("r", ...xs) === "r3", 5);
  check(rest<number[]>("r") === "r1", 6);
  check(boxed<[boolean]>(new Box<[number, boolean]>(), true) === 3, 7);
  check(boxed<[]>(new Box<[number]>()) === 2, 8);
  return failed;
}
