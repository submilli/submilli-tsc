// result: 0
// Operands TypeScript checks a second time after the expression they are
// part of (INT-006, D-230): each branch of a returned conditional, and the
// left operand of `||` when a generic call on the right reads its
// contextual type. Inside the loop the first check of `x!` gives the
// unfinished `never` of TypeScript's flow walk and the second the
// variable's type; the tree has the first, which typed the expression, and
// the module loads and runs.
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
function returned(c: boolean): number | string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      return c ? x! : "z";
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function added(c: boolean): number | string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      return c ? x! + 1 : "z";
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function either(c: boolean): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      const v = x! || id(7);
      acc = acc.concat(String(v));
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function tested(c: boolean): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    if (typeof x === "number") {
      if (x! || id(false)) {
        acc = acc.concat("t");
      }
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function main(): number {
  check(returned(true) === 5, 1);
  check(returned(false) === "sss", 2);
  check(added(true) === 6, 3);
  check(either(true) === "s55", 4);
  check(either(false) === "sss", 5);
  check(tested(true) === "stt", 6);
  return failed;
}
