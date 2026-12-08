// result: 0
// Row `missing-value` (INT-010), upstream's front-end test `locals.ts`
// (SUB-2148) as a script: an unannotated local initialized by a read that
// may find no value holds it as it is. Each use is decided as the read
// would be, and a `return` reads it: a missing value never leaves its
// function, or enters a function type, a field, an array element or a
// generic argument.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function identity<T>(x: T): T {
  return x;
}
function returned(r: Record<string, string>): string {
  const v = r["k"];
  return v;
}
function returnedOrNone(r: Record<string, string>): string | undefined {
  const v = r["k"];
  return v;
}
function message(read: () => string): string {
  try {
    return "=" + read();
  } catch (e) {
    return e instanceof Error ? e.message : "not an error";
  }
}
function main(): number {
  const r: Record<string, string> = { a: "A" };
  check(message(() => returned(r)) === "`v` is missing: `r[\"k\"]` on line 19 found no value", "return from a `string` function");
  check(returnedOrNone(r) === undefined, "return from a `string | undefined` function");
  check(message(() => { const v = r["k"]; const w = v; return w ?? "w0"; }) === "=w0", "a copy stays maybe missing");
  check(message(() => { let v = r["k"]; v = "set"; return v; }) === "=set", "assigning a value makes it present");
  check(message(() => { let v = r["k"]; v = r["a"]; return v; }) === "=A", "assigning another read");
  check(message(() => { const v = r["a"]; return v + "!"; }) === "=A!", "a present value reads as itself");
  check(
    message(() => { const v = r["k"]; const f = (): string => v; return f(); }) === "key \"k\" is missing from `r`; use `r[key] ?? …` or check `key in r` first",
    "a captured local throws at its read",
  );
  check(message(() => { const f = (): string => r["k"]; return f() ?? "x"; }).startsWith("key \"k\""), "an arrow returning the read");
  check(message(() => { const v = r["k"]; const o = { v }; return o.v; }).startsWith("`v` is missing"), "an object literal");
  check(message(() => { const v = r["k"]; return [v].join(); }).startsWith("`v` is missing"), "an array literal");
  check(message(() => { const v = r["k"]; return identity(v); }).startsWith("`v` is missing"), "a generic argument");
  check(message(() => { const xs: number[] = []; const first = xs[0]; return String(first * 2); }).startsWith("`first` is missing"), "arithmetic reads it");
  return failures;
}
