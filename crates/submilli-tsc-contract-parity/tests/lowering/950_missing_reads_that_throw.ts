// result: 0
// Row `missing-value` (INT-010), upstream's front-end test `reads_throw.ts`
// (SUB-2148) as a script: a read that finds no value and reaches no check
// throws `MissingValueError`, its own class, not a `RangeError`. A check
// never reaches into a call, or past a field read of the missing value.
// (The reads under `?.` are INT-140's.)
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
interface Item {
  name: string;
}
const someArray: number[] = [1];
function price(item: Item): number {
  return someArray[100];
}
function outcome(read: () => string): string {
  try {
    return "=" + read();
  } catch (e) {
    if (e instanceof RangeError) {
      return "RangeError";
    }
    return e instanceof Error ? e.name + ": " + e.message : "not an error";
  }
}
function main(): number {
  const a: Item[] = [{ name: "x" }];
  const r: Record<string, string> = {};
  const i = 5;
  const key = "k";
  check(
    outcome(() => a[i].name) === "MissingValueError: index 5 is out of range for `a` (length 1); use `a[5] ?? …` or `a.at(5)`",
    "a field read of a missing element throws at the element",
  );
  check(
    outcome(() => a.map((item) => r[item.name]).join()) === "MissingValueError: key \"x\" is missing from `r`; use `r[key] ?? …` or check `key in r` first",
    "a read in a callback",
  );
  check(
    outcome(() => String(price(a[0]))) === "MissingValueError: index 100 is out of range for `someArray` (length 1); use `someArray[100] ?? …` or `someArray.at(100)`",
    "a check never reaches into a call",
  );
  check(
    outcome(() => r[key]) === "MissingValueError: key \"k\" is missing from `r`; use `r[key] ?? …` or check `key in r` first",
    "a record read",
  );
  check(
    outcome(() => r.absent) === "MissingValueError: key \"absent\" is missing from `r`; use `r[key] ?? …` or check `key in r` first",
    "a dotted record read",
  );
  check(
    outcome(() => "ab"[7]) === "MissingValueError: index 7 is out of range (length 2); use `?? …` at the read, or `.at(7)`",
    "a string read",
  );
  const m = /(a)|(b)/.exec("b");
  if (m === null) throw new Error("no match");
  check(
    outcome(() => m[1]) === "MissingValueError: group 1 of `m` did not take part in the match; use `m[1] ?? …`",
    "a regex group",
  );
  let caught = "";
  try {
    const value: string = r[key];
    caught = value;
  } catch (e) {
    caught = (e instanceof Error && e.name === "MissingValueError" ? "missing" : "other") + (e instanceof RangeError ? " range" : "");
  }
  check(caught === "missing", "MissingValueError is not a RangeError");
  return failures;
}
