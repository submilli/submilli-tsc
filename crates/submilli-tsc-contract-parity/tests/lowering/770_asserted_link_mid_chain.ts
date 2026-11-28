// result: 0
// A call of a member ending a chain in parentheses under `!` that the
// chain goes on after (INT-087, I-438): `(x?.h.at!)?.(0)?.length`. Where
// a `?.` of the inner chain finds no value, the `!` finds `undefined` and
// throws a `TypeError` (O-42); where one after the call does, the chain
// gives `undefined`; a dispatched call inside, a `?.` after the link, a
// class's method, and a `delete` at the chain's end.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function run(f: () => unknown): string {
  try {
    return String(f());
  } catch (e) {
    return e instanceof TypeError ? "T" : "E";
  }
}
function length(x: { h: string } | undefined): unknown {
  return (x?.h.at!)?.(0)?.length;
}
type O = { g?: { f?: (n: number) => { k?: { v: number } } } };
function deep(o: O | undefined): unknown {
  return (o?.g?.f!)?.(2)?.k?.v;
}
class M {
  m(): string {
    return "mm";
  }
}
function method(o: { a?: M } | undefined): unknown {
  return (o?.a?.m!)?.()?.length;
}
type H = string | { at?: (i: number) => string | undefined };
function dispatched(x: { h: H } | undefined): unknown {
  return (x?.h.at!)?.(0)?.length;
}
type R = { p?: number };
function deleted(x: { g: () => R | undefined } | undefined): boolean {
  return delete (x?.g!)?.()?.p;
}
function main(): number {
  check(run(() => length({ h: "ab" })) === "1", 1);
  check(run(() => length({ h: "" })) === "undefined", 2);
  check(run(() => length(undefined)) === "T", 3);
  check(run(() => deep({ g: { f: (n: number) => ({ k: { v: n } }) } })) === "2", 4);
  check(run(() => deep({ g: { f: (n: number) => ({}) } })) === "undefined", 5);
  check(run(() => deep({ g: {} })) === "T", 6);
  check(run(() => deep({})) === "T", 7);
  check(run(() => deep(undefined)) === "T", 8);
  check(run(() => method({ a: new M() })) === "2", 9);
  check(run(() => method({})) === "T", 10);
  check(run(() => dispatched({ h: "ab" })) === "1", 11);
  check(run(() => dispatched({ h: { at: (i: number) => "xyz" } })) === "3", 12);
  check(run(() => dispatched({ h: {} })) === "T", 13);
  check(run(() => deleted({ g: () => ({ p: 1 }) })) === "true", 14);
  check(run(() => deleted({ g: () => undefined })) === "true", 15);
  check(run(() => deleted(undefined)) === "T", 16);
  return failed;
}
