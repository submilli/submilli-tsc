// result: 0
// Loop heads that write (INT-059): an assignment pattern as a `for…of`'s
// head (taken apart each pass, after the value is taken), a property or
// an element as a `for…of`'s or a `for…in`'s head (its receiver and key
// evaluated each pass, after the value), names written by the head read
// after the loop, `break` and `continue`, and closures of each pass.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function patterns(): string {
  let k = "";
  let v = 0;
  let out = "";
  const m: [string, number][] = [["a", 1], ["b", 2], ["c", 3]];
  for ([k, v] of m) {
    if (v === 2) {
      continue;
    }
    out += k + v;
  }
  let x = 0;
  let y = 0;
  const pts: { x: number; y?: number }[] = [{ x: 1, y: 2 }, { x: 3 }];
  for ({ x, y = 10 } of pts) {
    out += x * y;
  }
  const entries = new Map<string, number>([["p", 5]]);
  for ([k, v] of entries) {
    out += k + v;
  }
  return `${out}|${k}${v}${x}${y}`;
}
function members(): string {
  let out = "";
  const o = { p: 0, q: [0, 0] };
  for (o.p of [3, 4]) {
    out += o.p;
  }
  for (o.q[1] of [5, 6]) {
    out += o.q[1];
  }
  let i = 0;
  const idx = (): number => {
    out += "i";
    return i++;
  };
  const arr: number[] = [0, 0, 0];
  for (arr[idx()] of [7, 8]) {
    out += ".";
  }
  return `${out}|${arr.join(",")}|${o.p}`;
}
function keys(): string {
  let out = "";
  const holder = { s: "" };
  for (holder.s in { x: 1, yy: 2 }) {
    out += holder.s;
  }
  const rec: Record<string, string> = {};
  for (rec["key"] in { z: 1 }) {
    out += rec["key"];
  }
  return `${out}|${holder.s}`;
}
function closures(): string {
  let a = 0;
  const fs: (() => number)[] = [];
  for ([a] of [[1], [2]]) {
    const seen = a;
    fs.push(() => seen + a);
  }
  return fs.map((f) => f()).join(",");
}
function main(): number {
  check(patterns() === "a1c3230p5|p5310", 1);
  check(members() === "3456i.i.|7,8,0|4", 2);
  check(keys() === "xyyz|yy", 3);
  check(closures() === "3,4", 4);
  return failed;
}
