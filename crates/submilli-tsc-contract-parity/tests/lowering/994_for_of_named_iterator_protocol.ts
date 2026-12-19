// result: 0
// `for…of` and spreads over the named iterator protocol (row
// `named-iterator-protocol`, O-95, PRF-012): a class implementing
// `Iterable<T>`, an `Iterator<T>` value (a built-in's too), a union of
// iterators, a type parameter bounded by `Iterable<T>`, an object whose
// `iterator()` gives an iterator; `break` and `continue` through them;
// array and call spreads.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Count implements Iterator<number> {
  n: number;
  limit: number;
  // (PRF-020, D-933) declares `Iterator`'s optional `close`, which a class
  // implementing it must (`optional-member-width`); it holds no function, so
  // nothing is called at a `break`.
  readonly close?: () => void;
  constructor(limit: number) {
    this.n = 0;
    this.limit = limit;
  }
  next(): IteratorResult<number> {
    if (this.n >= this.limit) {
      return { done: true, value: undefined };
    }
    this.n += 1;
    return { done: false, value: this.n };
  }
}
class Range implements Iterable<number> {
  limit: number;
  constructor(limit: number) {
    this.limit = limit;
  }
  iterator(): Iterator<number> {
    return new Count(this.limit);
  }
}
function sum(xs: Iterable<number>): number {
  let t = 0;
  for (const x of xs) {
    t += x;
  }
  return t;
}
function bounded<T extends Iterable<number>>(t: T): number {
  let n = 0;
  for (const x of t) {
    n += x * 10;
  }
  return n;
}
function drained(it: Iterator<number>): string {
  let out = "";
  for (const x of it) {
    if (x === 2) continue;
    if (x === 4) break;
    out += x;
  }
  return out;
}
function either(it: Iterator<number> | Iterator<string>): string {
  let out = "";
  for (const x of it) {
    out += x;
  }
  return out;
}
function main(): number {
  check(sum(new Range(4)) === 10, 1);
  let t = 0;
  for (const x of new Range(3)) {
    t += x;
  }
  check(t === 6, 2);
  check(bounded(new Range(2)) === 30, 3);
  check(drained(new Count(9)) === "13", 4);
  const it: Iterator<number> = new Count(3);
  check(drained(it) === "13", 5);
  check(drained(it) === "", 6);
  const m = new Map<string, number>([["a", 1], ["b", 2]]);
  let keys = "";
  for (const k of m.keys()) {
    keys += k;
  }
  check(keys === "ab", 7);
  check(either(["x", "y"].values()) === "xy", 8);
  check(either(new Count(2)) === "12", 9);
  const spread = [...new Range(3)];
  check(spread.length === 3 && spread[2] === 3, 10);
  const counted: Iterator<number> = new Count(5);
  check(Math.max(...counted) === 5, 11);
  const shaped = { iterator: (): Iterator<string> => ["p", "q"].values() };
  let s = "";
  for (const c of shaped) {
    s += c;
  }
  check(s === "pq", 12);
  return failed;
}
