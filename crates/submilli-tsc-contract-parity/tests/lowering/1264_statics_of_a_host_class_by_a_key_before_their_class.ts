// result: 0
// `R[key()]` evaluates `R` before the key (INT-132 (b)): before `class R` has
// run it throws, and the key does not run.
let keys = 0;
function escapeKey(): "escape" {
  keys += 1;
  return "escape";
}
function eitherKey(): "from" | "compare" {
  keys += 1;
  return "compare";
}
function throwingKey(): "escape" {
  throw new RangeError("key");
}
function outcome(read: () => unknown): string {
  try {
    return String(read());
  } catch (error) {
    return error instanceof ReferenceError ? "early" : String(error);
  }
}
function all(): string {
  return [
    outcome(() => Pattern[escapeKey()](".")),
    outcome(() => Pattern[escapeKey()] === RegExp.escape),
    outcome(() => typeof (Pattern)[escapeKey()]),
    outcome(() => Pattern?.[escapeKey()]?.(".")),
    outcome(() => Pattern[throwingKey()]),
    outcome(() => Day[eitherKey()]("2020-01-01", "2020-01-01")),
    outcome(() => typeof Day[eitherKey()]),
  ].join();
}
const before = all();
const keysBefore = keys;
class Pattern extends RegExp {}
class Day extends Temporal.PlainDate {}

function main(): number {
  if (before !== "early,early,early,early,early,early,early") return 1;
  if (keysBefore !== 0) return 2;
  if (all() !== "\\.,true,function,\\.,RangeError: key,0,function") return 3;
  if (keys !== 6) return 4;
  return 0;
}
