// result: 0
// The forms of a chain whose `?.` tests a read that may find no value
// (row `missing-value`, INT-140, D-775), each at a check or a place, missing
// and present: two such `?.`s, one before a `?.` TypeScript tests, calls of
// an element and of a method, a `delete`, a local holding a read as the
// base, a conditional and a parenthesized chain as the base, a step after
// it (an element, `!`, a string's method), chains of a literal union, an
// object, a union, `unknown` and `void`, a base TypeScript narrowed, an
// arrow's written result and `??`, and a `??` on a chain whose inner step
// may find none.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
interface In {
  w: number;
}
interface Q {
  ys: number[];
  z?: In;
  inner: In;
  f(n: number): number;
  tag: "a" | "b";
  both: string | number;
  u: unknown;
}
function main(): number {
  const qs: Q[] = [{ ys: [4], inner: { w: 5 }, f: (n: number) => n * 2, tag: "a", both: 1, u: 2 }];
  const fs: ((n: number) => number)[] = [(n: number) => n + 1];
  const r: Record<string, Q> = {};
  const s = "ab";
  let i = 3;
  const dash: string = "-";
  const q = qs[0];
  // Two `?.`s that test reads that may find none.
  check(qs[i]?.ys[i]?.toFixed(0) === undefined, "two, the first missing");
  check(qs[0]?.ys[i]?.toFixed(0) === undefined, "two, the second missing");
  check(qs[0]?.ys[0]?.toFixed(0) === "4", "two, present");
  check((q?.ys[i]?.toFixed(0) ?? "-") === "-" && (q?.ys[0]?.toFixed(0) ?? "-") === "4", "?? on an inner step");
  // One before a `?.` TypeScript tests.
  check(qs[i]?.z?.w === undefined && qs[0]?.z?.w === undefined, "then an optional member");
  // Calls.
  check(fs[i]?.(1) === undefined && fs[0]?.(1) === 2, "an element's call");
  check(qs[i]?.f(3) === undefined && qs[0]?.f(3) === 6, "a method's call");
  check(r.k?.f(1) === undefined && r["k"]?.f(1) === undefined, "a record's method");
  check(s[i]?.toUpperCase() === undefined && s[0]?.toUpperCase() === "A", "a string's method");
  // A `delete`.
  const ds: { a?: number }[] = [{ a: 1 }];
  check(delete ds[i]?.a, "delete, missing");
  check(delete ds[0]?.a && ds[0].a === undefined, "delete, present");
  // Bases.
  const v = qs[i];
  check(v?.tag === undefined, "a local holding a read");
  check((v?.tag ?? dash) === dash, "a local holding a read, ??");
  check(((i > 2 ? qs[i] : qs[0])?.tag ?? dash) === dash, "a conditional");
  check((qs[i]?.ys)?.length === undefined, "a parenthesized chain");
  if (qs[i] !== undefined) {
    check(qs[i]?.tag === undefined, "a base TypeScript narrowed");
  }
  // Steps after it.
  check(qs[i]?.["tag"] === undefined && qs[0]?.["tag"] === "a", "an element step");
  check(qs[i]?.z!.w === undefined, "a `!` step");
  check(qs[i]?.inner.w === undefined && qs[0]?.inner.w === 5, "a member step");
  // The chain's types.
  check(qs[i]?.tag !== "a" && qs[0]?.tag === "a", "a literal union");
  check(qs[i]?.inner === undefined && qs[0]?.inner !== undefined, "an object");
  check(qs[i]?.both === undefined && qs[0]?.both === 1, "a union");
  check(qs[i]?.u === undefined && qs[0]?.u === 2, "unknown");
  const u: unknown = qs[i]?.u;
  check(u === undefined, "unknown, into its place");
  const logs: { log(): void }[] = [];
  logs[i]?.log();
  // Arrows.
  const f = (n: number): number | undefined => qs[n]?.inner.w;
  check(f(3) === undefined && f(0) === 5, "an arrow's written result");
  const g = (n: number) => qs[n]?.inner.w ?? -1;
  check(g(3) === -1 && g(0) === 5, "an arrow's ??");
  // In a loop.
  const kinds: string[] = [];
  for (const k of ["q"]) {
    kinds.push(qs[i]?.tag ?? k);
  }
  check(kinds[0] === "q", "in a loop");
  const nested: Record<string, number[]> = {};
  check(nested["k"]?.length === undefined && (nested.k?.[0] ?? 0) === 0, "a record's element");
  return failures;
}
