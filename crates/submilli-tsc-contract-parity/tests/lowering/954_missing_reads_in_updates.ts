// result: 0
// Row `missing-value` (INT-010), the updates of upstream's front-end test
// `updates_and_chains.ts` (SUB-2148): an update or a compound assignment
// of a key reads the old value once, and a missing key throws, as any
// read of it typed `number` does (the row's: JavaScript gives `NaN`). The
// chains through `?.` are INT-140's.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function error(f: () => void): string {
  try {
    f();
  } catch (e) {
    return e instanceof Error ? e.name + ": " + e.message : "not an error";
  }
  return "no error";
}
function main(): number {
  const r: Record<string, number> = { k: 2 };
  const k = "k";
  check(r.k++ === 2, "dot postfix result");
  r.k += 4;
  check(r[k]++ === 7, "index postfix result");
  r[k] -= 3;
  check(r.k === 5, "updates stored");
  let receivers = 0;
  let keys = 0;
  const receiver = (): Record<string, number> => {
    receivers++;
    return r;
  };
  const key = (): string => {
    keys++;
    return k;
  };
  check(receiver()[key()]++ === 5, "old value with effects");
  receiver()[key()] -= 2;
  check(receivers === 2 && keys === 2 && r.k === 4, "evaluate once");
  const empty: Record<string, number> = {};
  check(error(() => { empty.k++; }).includes("key"), "missing dot increment");
  check(error(() => { empty.k += 1; }).includes("key"), "missing dot compound");
  check(error(() => { empty[k]++; }).includes("key"), "missing index increment");
  check(error(() => { empty[k] -= 1; }).includes("key"), "missing index compound");
  const xs: number[] = [1];
  check(error(() => { xs[3]++; }).startsWith("MissingValueError"), "missing element increment");
  check(xs[0]++ === 1 && xs[0] === 2, "present element increment");
  return failures;
}
