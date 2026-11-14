// result: 0
// Expressions TypeScript checks more than once in ways the tree must not
// mix (INT-006, D-230): a parenthesized returned expression of a function
// with no return type, which inference checks inside its parentheses and
// the `return` checks again whole; a returned call, whose callee is
// checked alone before the call is; and a call that is the left operand
// of a `??` TypeScript leaves the right operand out of, which keeps the
// arguments it packs.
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
      return (x! || id(7));
    }
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function calling(): string {
  let r: string | number = 0;
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (typeof r === "string") {
      acc = acc.concat(r);
    }
    r = called(i > 1, seven);
    acc = acc.concat(String(r), ";");
  }
  return acc;
}
function called(c: boolean, p: () => number) {
  let g: (() => number) | string | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof g === "string") {
      acc = acc.concat("s");
    }
    if (typeof g === "function") {
      return g();
    }
    if (c) {
      g = p;
    }
  }
  return acc;
}
function joined(p: "a" | "b"): string {
  return p.concat("q") ?? "d";
}
function longer(c: boolean, p: "a" | "b"): string {
  return (c ? p : "b").concat("q", "r") ?? "d";
}
function main(): number {
  check(inferring() === "5|sss|", 1);
  check(calling() === "sss;sss7;", 2);
  check(joined("a") === "aq", 3);
  check(longer(true, "a") === "aqr", 4);
  check(longer(false, "a") === "bqr", 5);
  return failed;
}
