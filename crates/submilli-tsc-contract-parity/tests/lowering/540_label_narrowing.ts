// result: 0
// Narrowing through labels (INT-058): the checker's narrowing of a read
// after a labeled block that a `break` leaves early (the union of the
// ways out), inside the block after its guard, after a loop that a
// `break` of an outer label leaves, and of a value assigned before a
// `continue` of an outer loop.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function guarded(v: string | number): string {
  let out = "";
  check: {
    if (typeof v === "string") {
      out += v.length;
      break check;
    }
    out += v + 1;
  }
  out += typeof v;
  return out;
}
function assigned(xs: number[]): string {
  let last: string | number = "none";
  outer: for (const x of xs) {
    for (const y of [1, 2]) {
      if (x === y) {
        last = x * 10;
        break outer;
      }
    }
    last = "seen" + x;
  }
  if (typeof last === "number") {
    return "n" + (last + 1);
  }
  return last.toUpperCase();
}
function carried(xs: (number | null)[]): number {
  let total = 0;
  outer: for (const x of xs) {
    let v: number | null = x;
    for (const r of [1, 2]) {
      if (v === null) continue outer;
      total += v * r;
      v = null;
    }
  }
  return total;
}
function main(): number {
  check(guarded("abc") === "3string", 1);
  check(guarded(4) === "5number", 2);
  check(assigned([5, 2, 7]) === "n21", 3);
  check(assigned([5, 6]) === "SEEN6", 4);
  check(carried([1, null, 3]) === 4, 5);
  return failed;
}
