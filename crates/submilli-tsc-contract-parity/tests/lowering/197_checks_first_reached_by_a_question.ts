// result: 0
// Expressions that TypeScript checks once and keeps, first reached by a
// question (INT-006, D-230): the initializer of a declaration with no
// type, read by a flow walk through the loop's back edge before the
// declaration is checked, or by the always-truthy test's look at the
// body of an `if`; the expression of a `return` in a function with no
// return type, first inferred by its caller. A question inside such a
// check, or after it, replaces none of its records: the tree is the one
// the same function has when it is declared first.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(v: T): T {
  return v;
}
function seven(): number {
  return 7;
}
function caller(): string {
  return later(true).concat("|", later(false));
}
function later(c: boolean) {
  let x: string | number | null = "a";
  let w: string | number = 0;
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      const v = x! || id(7);
      w = v;
      return acc.concat(String(w));
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function unreached(x: "a" | "b", u: unknown): string {
  let acc = "";
  if (x !== "a" && x !== "b") {
    let p: boolean | string = true;
    let t: number | string = 0;
    let i = 0;
    while (i < 1) {
      i = i + 1;
      if (typeof t === "number") {
        acc = acc.concat("n");
      }
      if (typeof u === "number") {
        acc = acc.concat("n");
      }
      p = "";
      const v = p && !x ? 1 : "s";
      t = v;
      acc = acc.concat(String(v), ",");
    }
  }
  return acc.concat("R");
}
function backEdge(c: boolean): string {
  let x: string | number | null = "a";
  let t: number | string = 0;
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof t === "string") {
      acc = acc.concat("T");
    }
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      const v = x! || id(7);
      t = v;
      acc = acc.concat(String(v));
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function inferring(): string {
  let t: number | string = 0;
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (typeof t === "string") {
      acc = acc.concat("T");
    }
    t = returned(i === 1);
    acc = acc.concat(String(t), "|");
  }
  return acc;
}
function returned(c: boolean) {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      return x! || id(7);
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function looked(c: boolean, trim: () => number): string {
  let x: string | number | null = 5;
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "number") {
      acc = acc.concat("n");
    }
    if (typeof x === "string") {
      if (trim) {
        const v = (x! || id("q")) === "z" ? "a" : "b";
        acc = acc.concat(v.trim(), String(trim()));
      }
    }
    if (c) {
      x = " ab ";
    }
  }
  return acc;
}
function main(): number {
  check(caller() === "s5|sss", 1);
  check(unreached("a", 1) === "R", 2);
  check(backEdge(true) === "s55", 3);
  check(backEdge(false) === "sss", 4);
  check(inferring() === "5|sss|", 5);
  check(looked(true, seven) === "nb7b7", 6);
  check(looked(false, seven) === "nnn", 7);
  return failed;
}
