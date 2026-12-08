// result: 0
// A clause that runs into the next is TypeScript's TS7029 in submilli mode
// (INT-008, `noFallthroughCasesInSwitch`); `// @ts-ignore` above each one
// suppresses it, so the program runs as JavaScript runs it.
// Labels at the top level, in closures, in nested and generic functions
// and in `switch`es (INT-058): a top-level labeled loop and block, whose
// flags are in a block of the top level; a closure with labels of its
// own inside a labeled loop; a closure of each pass of a `for` whose
// `let` a `continue` of an outer loop leaves; a `switch` whose clauses
// run on, with a labeled block and a `break` of an outer loop in a
// clause; a label of a `switch` broken from a loop in a clause.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let top = "";
rows: for (let i = 0; i < 3; i++) {
  for (let j = 0; j < 3; j++) {
    if (j === 2) continue rows;
    if (i === 2) break rows;
    top += "" + i + j;
  }
}
done: {
  if (top.length > 0) break done;
  top = "none";
}
function closures(): string {
  let out = "";
  const fs: (() => number)[] = [];
  outer: for (let i = 0; i < 3; i++) {
    for (let j = 0; j < 3; j++) {
      fs.push(() => i * 10 + j);
      if (j === 1) continue outer;
    }
  }
  for (const f of fs) {
    out += f() + ",";
  }
  outer: for (const x of [1, 2]) {
    const g = (n: number): number => {
      let t = 0;
      inner: for (let k = 0; k < n; k++) {
        for (const y of [1, 2, 3]) {
          if (y === 3) continue inner;
          if (k === 2) break inner;
          t += y;
        }
      }
      return t;
    };
    out += g(x + 2) + ";";
    if (x === 1) continue outer;
  }
  return out;
}
function nested(n: number): number {
  function count<T>(xs: T[], stop: T): number {
    let c = 0;
    scan: for (const x of xs) {
      for (let r = 0; r < 2; r++) {
        if (x === stop) break scan;
        c++;
      }
    }
    return c;
  }
  return count([1, 2, n, 4], n) + count(["a", "b"], "b");
}
function clauses(k: number): string {
  let out = "";
  loop: for (let i = 0; i < 3; i++) {
    switch (k + i) {
      // @ts-ignore
      case 1:
        out += "a";
      // @ts-ignore
      case 2:
        block: {
          if (i === 1) break block;
          out += "b";
        }
        out += "c";
        if (i === 2) break loop;
      case 3:
        out += "d";
        break;
      default:
        out += "e";
        continue loop;
    }
    out += ";";
  }
  return out;
}
function brokenSwitch(k: number): string {
  let out = "";
  sw: switch (k) {
    // @ts-ignore
    case 0:
      for (const x of [1, 2, 3]) {
        if (x === 2) break sw;
        out += x;
      }
      out += "never";
    case 1:
      out += "one";
  }
  return out + "!";
}
function main(): number {
  check(top === "00011011", 1);
  check(closures() === "0,1,10,11,20,21,6;6;", 2);
  check(nested(3) === 6, 3);
  check(clauses(1) === "abcd;cd;d;", 4);
  check(clauses(3) === "d;ee", 5);
  check(brokenSwitch(0) === "1!" && brokenSwitch(1) === "one!", 6);
  return failed;
}
