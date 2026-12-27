// result: 0
// `Date.UTC` (INT-155, row `absent-globals`' exception, D-1003), the one
// member the prelude's `Date` holds: the milliseconds from the epoch, with
// JavaScript's defaults, its two-digit years, fields past their range,
// fractions and `NaN`s; its arguments evaluated once, in order; as a member
// named each way, and as a function value called with every argument.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function note(name: string, value: number): number {
  log += name;
  return value;
}
const START = Date.UTC(2026, 0, 1);
class Clock {
  static readonly base = Date.UTC(2026);
  at(day: number): number {
    return Clock.base + (day - 1) * 86_400_000;
  }
}
function parsed(text: string): number {
  const [year, month, day] = text.split("-").map(Number);
  return Date.UTC(year, month - 1, day);
}
function apply(f: (year: number, month?: number) => number): number {
  return f(2026, 3);
}
interface Date { ms: number }
function main(): number {
  check(START === 1767225600000 && Date.UTC(2026) === START, 1);
  check(Date.UTC(2024, 1, 29, 23, 59, 59, 999) === 1709251199999, 2);
  check(Date.UTC(1970, 0) === 0 && Date.UTC(1969, 11, 31) === -86400000, 3);
  check(Date.UTC(99) === 915148800000 && Date.UTC(100) === -59011459200000, 4);
  check(Date.UTC(2024, 12, 1) === 1735689600000 && Date.UTC(2024, 0, 0) === 1703980800000, 5);
  check(Date.UTC(2024.9, 1.9, 1.9, 1.9, 1.9, 1.9, 1.9) === 1706749261001, 6);
  check(Date.UTC(275760, 8, 13) === 8.64e15 && Number.isNaN(Date.UTC(275760, 8, 13, 0, 0, 0, 1)), 7);
  const absent: number | undefined = log === "" ? undefined : 1;
  check(Number.isNaN(Date.UTC(NaN)) && Number.isNaN(Date.UTC(2024, undefined)) && Number.isNaN(Date.UTC(2024, 0, absent)), 8);
  check(Date.UTC(note("a", 2024), note("b", 0), note("c", 2)) === 1704153600000 && log === "abc", 9);
  check((Date).UTC(2026) + Date["UTC"](1970, 0, 2) + Date[`UTC`](1970) === START + 86400000, 10);
  check(Date?.UTC(2026) === START && Date.UTC?.(2026) === START, 11);
  check(new Clock().at(3) === Date.UTC(2026, 0, 3) && parsed("2026-03-04") === 1772582400000, 12);
  const held = Date.UTC;
  check(held(2026, 0, 1, 0, 0, 0, 0) === START && held === Date.UTC && typeof Date.UTC === "function", 13);
  check(apply((y, m) => Date.UTC(y, m)) === 1775001600000, 14);
  const own: Date = { ms: Date.UTC(1970, 0, 1, 0, 0, 1) };
  check(own.ms === 1000, 15);
  check(Temporal.Instant.fromEpochMilliseconds(START).toString() === "2026-01-01T00:00:00Z", 16);
  return failed;
}
