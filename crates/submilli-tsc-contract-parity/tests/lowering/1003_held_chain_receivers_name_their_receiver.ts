// result: 0
// Row `missing-value` (INT-010) under a `?.` whose value a temporary holds
// (D-403; INT-146, D-816): a member (`b.maybe?.[4]`, read once, as a getter
// would run again), a `let` assigned after its declaration, a variable the
// checker narrowed at the `?.`. A read of the rest that finds no value
// throws the read's `MissingValueError` (JavaScript a `TypeError`), whose
// message names the receiver as the plain read's does
// (`b.maybe![4]`). The back end at the pin names no receiver for a held
// temporary: the ledger holds this script to that (SUB-2702, I-732).
// Where the value is present or nullish, JavaScript's results.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function outcome(read: () => string): string {
  try {
    return "=" + read();
  } catch (e) {
    return e instanceof Error ? e.name + ": " + e.message : "not an error";
  }
}
function missing(name: string): string {
  return "MissingValueError: index 4 is out of range for `" + name + "` (length 1); use `" + name + "[4] ?? …` or `" + name + ".at(4)`";
}
const xs: number[] = [1];
interface Box {
  maybe?: number[];
  inner: { maybe?: number[] };
}
function pick(n: number): number[] | undefined {
  return n > 0 ? xs : undefined;
}
function assigned(n: number): string {
  let l: number[] | undefined = undefined;
  l = pick(n);
  return outcome(() => l?.[4].toFixed(0) ?? "u");
}
function narrowed(v: number[] | string | undefined): string {
  if (typeof v === "string") {
    return "s";
  }
  return outcome(() => v?.[4].toFixed(0) ?? "u");
}
function main(): number {
  const b: Box = { maybe: xs, inner: { maybe: xs } };
  check(outcome(() => b.maybe?.[4].toFixed(0) ?? "u") === missing("b.maybe"), "1: a member");
  check(outcome(() => b.inner.maybe?.[4].toFixed(0) ?? "u") === missing("b.inner.maybe"), "2: a member's member");
  check(assigned(1) === missing("l"), "3: a `let` assigned after its declaration");
  check(narrowed(xs) === missing("v"), "4: a variable the checker narrowed");
  // Present and nullish values, JavaScript's results.
  const e: Box = { inner: {} };
  check(outcome(() => e.maybe?.[4].toFixed(0) ?? "u") === "=u", "5: a nullish member");
  check(outcome(() => b.maybe?.[0].toFixed(0) ?? "u") === "=1", "6: a present element");
  check(assigned(0) === "=u", "7: a nullish `let`");
  check(narrowed(undefined) === "=u", "8: a nullish narrowed variable");
  return failures;
}
