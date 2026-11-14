// result: 0
// An assignment in a loop whose right side TypeScript's flow walk reads
// again while the loop's analysis is unfinished (INT-006, D-230): the
// tree has the types of the statement's own check, where `x` is of its
// declared type, and not the narrower ones of that reading.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function flip(p: "a" | "b", q: boolean): string {
  let x: 0 | 1 = 1;
  let k = 0;
  while (k < 3) {
    k = k + 1;
    if (q) {
      break;
    }
  }
  let j = 0;
  while (j < 2) {
    j = j + 1;
    x = !x && p !== "b" ? 1 : 0;
  }
  return String(x);
}
function count(q: boolean): string {
  let x: string | number = "s";
  let k = 0;
  while (k < 3) {
    k = k + 1;
    if (q) {
      break;
    }
  }
  let j = 0;
  while (j < 2) {
    j = j + 1;
    x = typeof x === "string" ? 1 : x + 1;
  }
  return String(x);
}
function keep(q: boolean, s: string | number): string {
  let x: string | number = "s";
  let k = 0;
  while (k < 3) {
    k = k + 1;
    if (q) {
      break;
    }
  }
  let j = 0;
  while (j < 2) {
    j = j + 1;
    x = typeof x === "number" ? x + 1 : s;
  }
  return String(x);
}
function main(): number {
  check(flip("a", false) === "1", 1);
  check(flip("b", false) === "0", 2);
  check(flip("a", true) === "1", 3);
  check(count(false) === "2", 4);
  check(count(true) === "2", 5);
  check(keep(false, 5) === "6", 6);
  check(keep(false, "t") === "t", 7);
  return failed;
}
