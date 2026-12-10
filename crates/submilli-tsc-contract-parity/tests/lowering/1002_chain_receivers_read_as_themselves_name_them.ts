// result: 0
// console: index 4 is out of range for `maybe` (length 1); use `maybe[4] ?? …` or `maybe.at(4)`
// Row `missing-value` (INT-010) under a `?.` (INT-146, I-715, D-816): a
// `?.` that tests a binding never assigned after its declaration (a
// `const`, a parameter, a module-level `const`, a destructured `const`; the
// checker's `isConstantReference`) reads the binding itself where the rest
// of the chain reads the value, so a read that finds no value names the
// receiver in its `MissingValueError`, as the plain read `xs[4]` does.
// JavaScript throws a `TypeError` there (`.toFixed` of `undefined`); the
// row throws the read's `MissingValueError`. Where the value is present or
// nullish, the chain gives JavaScript's results.
const xs: number[] = [1];
const maybe: number[] | undefined = xs.length > 0 ? xs : undefined;
try {
  maybe?.[4].toFixed(0);
} catch (e: MissingValueError) {
  console.log(e.message);
}
const top: number[] | undefined = xs.length > 0 ? xs : undefined;
const none: number[] | undefined = xs.length > 5 ? xs : undefined;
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
function ofParameter(p: number[] | undefined): string {
  return outcome(() => p?.[4].toFixed(0) ?? "u");
}
function ofParameterDirectly(p: number[] | undefined): string {
  try {
    return "=" + (p?.[4].toFixed(0) ?? "u");
  } catch (e) {
    return e instanceof Error ? e.name + ": " + e.message : "not an error";
  }
}
function ofNullable(q: number[] | null | undefined): string {
  return outcome(() => q?.[4].toFixed(0) ?? "u");
}
function present(p: number[] | undefined): string {
  return outcome(() => p?.[0].toFixed(0) ?? "u");
}
function call(f: ((n: number) => number) | undefined): string {
  return outcome(() => String(f?.(4)));
}
function method(p: number[] | undefined): string {
  return outcome(() => String(p?.indexOf(1)));
}
function ofNull(p: null): string {
  return String(p?.[0]);
}
interface Holder {
  m?: number[];
}
function main(): number {
  const local: number[] | undefined = xs.length > 0 ? xs : undefined;
  let direct = "";
  try {
    direct = "=" + (local?.[4].toFixed(0) ?? "u");
  } catch (e) {
    direct = e instanceof Error ? e.name + ": " + e.message : "not an error";
  }
  check(direct === missing("local"), "1: a local read directly");
  check(outcome(() => local?.[4].toFixed(0) ?? "u") === missing("local"), "2: a captured local");
  check(ofParameter(xs) === missing("p"), "3: a parameter");
  check(ofParameterDirectly(xs) === missing("p"), "4: a parameter read directly");
  check(outcome(() => top?.[4].toFixed(0) ?? "u") === missing("top"), "5: a module-level binding");
  check(ofNullable(xs) === missing("q"), "6: a value that may be null or undefined");
  const holder: Holder = { m: xs };
  const { m } = holder;
  check(outcome(() => m?.[4].toFixed(0) ?? "u") === missing("m"), "7: a destructured binding");
  // Present and nullish values, JavaScript's results.
  check(ofParameter(undefined) === "=u", "8: a nullish parameter");
  check(ofNullable(null) === "=u", "9: a null value");
  check(outcome(() => none?.[4].toFixed(0) ?? "u") === "=u", "10: a nullish module-level binding");
  check(present(xs) === "=1", "11: a present element");
  check(call((n) => n + 1) === "=5", "12: a call of a present function");
  check(call(undefined) === "=undefined", "13: a call of a nullish function");
  check(method(xs) === "=0", "14: a method of a present value");
  check(method(undefined) === "=undefined", "15: a method of a nullish value");
  check(outcome(() => String(local?.[0]?.toFixed(1))) === "=1.0", "16: a later `?.` of a present element");
  check(outcome(() => String(local?.[4]?.toFixed(1))) === "=undefined", "17: a later `?.` of a missing element");
  check(ofNull(null) === "undefined", "18: a value only ever null");
  check(outcome(() => top?.[0].toFixed(0) ?? "u") === "=1", "19: a present module-level binding");
  let presentDirect = "";
  try {
    presentDirect = "=" + (local?.[0].toFixed(0) ?? "u");
  } catch (e) {
    presentDirect = "thrown";
  }
  check(presentDirect === "=1", "20: a present local read directly");
  return failures;
}
