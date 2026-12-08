// result: 0
// A clause that runs into the next is TypeScript's TS7029 in submilli mode
// (INT-008, `noFallthroughCasesInSwitch`); `// @ts-ignore` above each one
// suppresses it, so the program runs as JavaScript runs it.
// Labels the contract's own jumps express (INT-058): a label no jump
// names; a `break` or `continue` with the label of its own innermost loop;
// a `break` of a labeled block, a labeled `if`, a labeled `switch` and a
// labeled `try`; a label of a `break` that names itself; labels on a
// label; a `continue` that names its loop through a `switch`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function unnamed(xs: number[]): number {
  let t = 0;
  each: for (const x of xs) {
    t += x;
  }
  step: t++;
  block: {
    t *= 2;
  }
  return t;
}
function own(xs: number[]): string {
  let out = "";
  outer: for (let i = 0; i < xs.length; i++) {
    if (xs[i] < 0) continue outer;
    if (xs[i] > 9) break outer;
    out += xs[i];
  }
  let j = 0;
  again: while (j < 5) {
    j++;
    if (j === 2) continue again;
    out += "w" + j;
    if (j === 3) break again;
  }
  let k = 0;
  more: do {
    k++;
    if (k === 1) continue more;
    out += "d" + k;
  } while (k < 3);
  return out;
}
function blocks(k: number): string {
  let out = "";
  first: {
    out += "a";
    if (k > 0) break first;
    out += "b";
  }
  guarded: if (k > 1) {
    out += "c";
    if (k > 2) break guarded;
    out += "d";
  } else {
    out += "e";
    break guarded;
  }
  chosen: switch (k) {
    case 1:
      out += "1";
      break chosen;
    // @ts-ignore
    case 2:
      out += "2";
    default:
      out += "x";
  }
  tried: try {
    out += "t";
    if (k === 3) break tried;
    out += "u";
  } finally {
    out += "f";
  }
  self: break self;
  return out;
}
function stacked(xs: number[]): number {
  let t = 0;
  a: b: for (const x of xs) {
    if (x === 1) continue a;
    if (x === 2) continue b;
    if (x === 5) break b;
    t += x;
  }
  c: d: {
    if (t > 0) break c;
    t = -1;
  }
  return t;
}
function throughSwitch(xs: number[]): string {
  let out = "";
  loop: for (const x of xs) {
    switch (x) {
      case 0:
        continue loop;
      case 1:
        out += "one";
        break;
    }
    out += ",";
  }
  return out;
}
function main(): number {
  check(unnamed([1, 2]) === 8, 1);
  check(own([1, -1, 2, 10, 3]) === "12w1w3d2d3", 2);
  check(blocks(0) === "abextuf", 3);
  check(blocks(1) === "ae1tuf", 4);
  check(blocks(2) === "acd2xtuf", 5);
  check(blocks(3) === "acxtf", 6);
  check(stacked([1, 2, 3, 4, 5, 6]) === 7, 7);
  check(stacked([1]) === -1, 8);
  check(throughSwitch([0, 1, 2]) === "one,,", 9);
  return failed;
}
