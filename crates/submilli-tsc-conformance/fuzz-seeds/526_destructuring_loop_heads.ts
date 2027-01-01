// result: 0
// Patterns as `for…of` heads (INT-057): `const` and `let` heads, a
// `Map`'s entries, `Object.entries`, objects with defaults, nested
// arrays, names captured per pass, a `let` name written in the body,
// `break` and `continue`, and a pattern in a `for`'s head; an array
// pattern of a string, a `Set` and a `Map` (collected first, I-032).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function entries(): string {
  const m = new Map<string, number>([["a", 1], ["b", 2]]);
  let out = "";
  for (const [k, v] of m) {
    out += k + v;
  }
  for (const [key, value] of Object.entries({ p: 5, q: 6 })) {
    out += key + value;
  }
  return out;
}
function objects(): number {
  const pts: { x: number; y?: number }[] = [{ x: 1, y: 2 }, { x: 3 }];
  let sum = 0;
  for (let { x, y = 100 } of pts) {
    x = x * 10;
    sum += x + y;
  }
  return sum;
}
function nested(): string {
  const rows: [number, [string, boolean]][] = [[1, ["a", true]], [2, ["b", false]]];
  let out = "";
  for (const [i, [s, flag]] of rows) {
    if (!flag) {
      continue;
    }
    out += i + s;
  }
  for (const [i] of rows) {
    if (i > 1) {
      break;
    }
    out += "!";
  }
  return out;
}
function captured(): string {
  const fs: (() => number)[] = [];
  const ps: [number, number][] = [[1, 2], [3, 4]];
  for (const [a, b] of ps) {
    fs.push(() => a + b);
  }
  return fs.map((f) => f()).join(",");
}
function forHead(): string {
  let out = "";
  for (let [i, j] = [0, 3]; i < j; i++, j--) {
    out += `${i}${j}`;
  }
  return out;
}
function iterables(): string {
  const [c0, c1, ...cs] = "héllo";
  const [s0, , s2] = new Set<number>([4, 5, 6]);
  const [[k, v]] = new Map<string, number>([["k", 1]]);
  return `${c0}${c1}${cs.length}${s0}${s2}${k}${v}`;
}
function main(): number {
  check(entries() === "a1b2p5q6", 1);
  check(objects() === 10 + 2 + 30 + 100, 2);
  check(nested() === "1a!", 3);
  check(captured() === "3,7", 4);
  check(forHead() === "0312", 5);
  check(iterables() === "hé346k1", 6);
  return failed;
}
