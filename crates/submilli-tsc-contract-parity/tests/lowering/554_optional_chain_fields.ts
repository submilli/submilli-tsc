// result: 0
// Optional chains of fields (INT-062): `o?.p` reads the field of an
// object and gives `undefined` for `null` or `undefined`, without reading
// further; each `?.` tests the value before it, and a step after a `?.`
// that found no value is not evaluated (its key and arguments neither).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Inner {
  c: number;
  d?: number;
}
interface Outer {
  b: Inner;
  e?: Inner;
  n: Inner | null;
}
let reads = 0;
function outer(o: Outer | undefined): Outer | undefined {
  reads = reads + 1;
  return o;
}
function absent(): Outer | undefined {
  return undefined;
}
function empty(): Outer | null {
  return null;
}
function main(): number {
  const full: Outer = { b: { c: 1, d: 2 }, e: { c: 3 }, n: null };
  const none = absent();
  const nothing = empty();
  const some = outer(full);
  check(some?.b.c === 1, 1);
  check(none?.b.c === undefined, 2);
  check(nothing?.b.c === undefined, 3);
  check(some?.e?.c === 3, 4);
  check(some?.b?.d === 2, 5);
  check(some?.e?.d === undefined, 6);
  check(some?.n?.c === undefined, 7);
  check(none?.e?.d === undefined, 8);
  // The value before `?.` is evaluated once.
  check(outer(full)?.b.c === 1 && reads === 2, 9);
  check(outer(undefined)?.b.c === undefined && reads === 3, 10);
  // A chain's value is the field's, which `??` and `+` read.
  const total = (some?.e?.c ?? 0) + (none?.b.c ?? 10);
  check(total === 13, 11);
  // Parentheses end a chain: `(a?.b).c` reads `c` of what the chain gives.
  check((full?.b).c === 1, 12);
  return failed;
}
