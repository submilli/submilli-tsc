// result: 0
// A `?.` of a variable never assigned reads the variable again (INT-146,
// D-816); a later `?.` of the same chain holds that value. A narrowing of
// the whole chain (`=== undefined`, `!`, a `switch` case, a `delete`),
// which does not narrow the variable, gives a narrowed read of the chain
// that reads through it to the variable (the review of INT-146, round 1).
// Each runs as JavaScript does. (No call stands between a test and a
// narrowed read, not even in another branch: since PRF-025 a call ends a
// path's narrowing, row `path-narrowing-across-calls`.)
interface I {
  s?: string;
}
interface O {
  inner?: I;
}
const xo: O | undefined = pick(true);
function pick(present: boolean): O | undefined {
  return present ? { inner: { s: "m" } } : undefined;
}
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function deleted(o: O | undefined): string {
  delete o?.inner?.s;
  return String(o?.inner?.s);
}
function deletedTop(): string {
  delete xo?.inner?.s;
  return String(xo?.inner?.s);
}
function compared(o: O | undefined): string {
  if (o?.inner?.s !== undefined) return "s" + o?.inner?.s;
  return "u" + String(o?.inner?.s);
}
function negated(c: { a?: { flag?: boolean } } | undefined): string {
  if (!c?.a?.flag) return "f" + String(c?.a?.flag);
  return "t";
}
function coalesced(c: { a?: { name?: string } } | undefined): string {
  if (c?.a?.name === undefined) return c?.a?.name ?? "anon";
  return c?.a?.name;
}
function element(m: { xs?: number[] } | undefined): string {
  if (m?.xs?.[0] !== undefined) return "x" + m?.xs?.[0];
  return "u" + String(m?.xs?.[0]);
}
function switched(o: { a?: { k?: number } } | undefined): string {
  switch (o?.a?.k) {
    default:
      return "d" + o?.a?.k;
    case undefined:
      return "u" + String(o?.a?.k);
  }
}
function asserted(o: { a?: { b?: number } } | undefined): string {
  if (o?.a!.b !== undefined) return "b" + o?.a!.b;
  return "u" + String(o?.a!.b);
}
function single(o: { p?: number } | undefined): string {
  if (o?.p !== undefined) return "p" + o?.p;
  return "u" + String(o?.p);
}
function main(): number {
  check(deleted({ inner: { s: "a" } }) === "undefined", "1: a delete, present");
  check(deleted(undefined) === "undefined", "2: a delete, nullish");
  check(deleted({}) === "undefined", "3: a delete, no inner");
  check(deletedTop() === "undefined", "4: a delete of a module-level binding");
  check(compared(undefined) === "uundefined", "5: compared, nullish");
  check(compared({ inner: {} }) === "uundefined", "6: compared, no member");
  check(compared({ inner: { s: "a" } }) === "sa", "7: compared, present");
  check(negated(undefined) === "fundefined", "8: negated, nullish");
  check(negated({ a: { flag: false } }) === "ffalse", "9: negated, false");
  check(negated({ a: { flag: true } }) === "t", "10: negated, true");
  check(coalesced(undefined) === "anon", "11: coalesced, nullish");
  check(coalesced({ a: { name: "n" } }) === "n", "12: coalesced, present");
  check(element({ xs: [] }) === "uundefined", "13: an element, missing");
  check(element({ xs: [3] }) === "x3", "14: an element, present");
  check(element(undefined) === "uundefined", "15: an element, nullish");
  check(switched(undefined) === "uundefined", "16: a switch, nullish");
  check(switched({ a: { k: 2 } }) === "d2", "17: a switch, present");
  check(asserted({ a: {} }) === "uundefined", "18: asserted, no member");
  check(asserted({ a: { b: 4 } }) === "b4", "19: asserted, present");
  check(single(undefined) === "uundefined", "20: one `?.`, nullish");
  check(single({ p: 5 }) === "p5", "21: one `?.`, present");
  return failures;
}
