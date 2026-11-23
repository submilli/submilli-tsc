// result: 0
// Jumps that leave loops and frames on their way to their target
// (INT-058): `break` and `continue` of an outer loop of each kind (`for`
// with its update, `while`, `do`…`while`, `for…of`, `for…in`), from a
// `switch`, from three loops deep, and a `break` of a labeled block from
// inside a loop; a `break` or `continue` with no label inside a labeled
// block, which ends the loop around the block; a loop entered again after
// a `break` that left it.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function grid(n: number): string {
  let out = "";
  rows: for (let i = 0; i < n; i++) {
    for (let j = 0; j < n; j++) {
      if (j > i) continue rows;
      if (i * j === 4) break rows;
      out += "" + i + j + ",";
    }
    out += "|";
  }
  return out;
}
function kinds(): string {
  let out = "";
  let i = 0;
  w: while (i < 4) {
    i++;
    let j = 0;
    do {
      j++;
      if (j === 2) continue w;
      if (i === 3) break w;
      out += "" + i + j;
    } while (j < 3);
    out += "!";
  }
  const keys = { a: 1, b: 2, c: 3 };
  k: for (const key in keys) {
    for (const x of [1, 2]) {
      if (key === "b") continue k;
      if (key === "c" && x === 2) break k;
      out += key + x;
    }
    out += ";";
  }
  return out;
}
function fromSwitch(xs: number[]): string {
  let out = "";
  loop: for (const x of xs) {
    switch (x) {
      case 0:
        out += "z";
        break loop;
      case 1:
        for (;;) {
          continue loop;
        }
      default:
        out += x;
    }
    out += ".";
  }
  return out;
}
function deep(): string {
  let out = "";
  a: for (let i = 0; i < 3; i++) {
    for (let j = 0; j < 3; j++) {
      for (let k = 0; k < 3; k++) {
        if (k === 1 && j === 1) continue a;
        if (i === 2) break a;
        out += "" + i + j + k;
      }
    }
  }
  return out;
}
function blockFromLoop(xs: number[]): number {
  let found = -1;
  search: {
    for (let i = 0; i < xs.length; i++) {
      if (xs[i] === 7) {
        found = i;
        break search;
      }
    }
    found = -2;
  }
  return found;
}
function plainInBlock(xs: number[]): string {
  let out = "";
  for (const x of xs) {
    inner: {
      if (x === 1) continue;
      if (x === 3) break;
      if (x === 2) break inner;
      out += "x" + x;
    }
    out += ",";
  }
  return out;
}
function again(rounds: number): number {
  let total = 0;
  for (let r = 0; r < rounds; r++) {
    outer: for (let i = 0; i < 5; i++) {
      for (let j = 0; j < 5; j++) {
        if (j === 2) break outer;
        total++;
      }
    }
    total += 100;
  }
  return total;
}
function main(): number {
  check(grid(4) === "00,10,11,20,21,", 1);
  check(kinds() === "1121a1a2;c1", 2);
  check(fromSwitch([2, 1, 3, 0, 4]) === "2.3.z", 3);
  check(deep() === "000001002010100101102110", 4);
  check(blockFromLoop([1, 7, 3]) === 1 && blockFromLoop([1]) === -2, 5);
  check(plainInBlock([0, 1, 2, 4, 3, 5]) === "x0,,x4,", 6);
  check(again(2) === 204, 7);
  return failed;
}
