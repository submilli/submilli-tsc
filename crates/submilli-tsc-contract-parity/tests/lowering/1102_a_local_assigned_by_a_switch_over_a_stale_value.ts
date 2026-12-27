// result: undefined
// A `switch` over every member of `b.v`'s narrowed type assigns `n`, says
// TypeScript, past a call that stored another member: no clause runs, and
// JavaScript reads the unassigned `n` as `undefined` (PRF-034, row
// `stale-switch-assignment`). The back end traps where it reads the local.
interface Box {
  v: "a" | "b" | "c";
}
function change(b: Box): void {
  b.v = "c";
}
function pick(b: Box): number {
  if (b.v !== "c") {
    change(b);
    let n: number;
    switch (b.v) {
      case "a":
        n = 1;
        break;
      case "b":
        n = 2;
        break;
    }
    return n;
  }
  return 0;
}
function main(): string {
  return String(pick({ v: "a" }));
}
