// result: 3,tdz|3,-2|7,-1|3,tdz|1,tdz|4,tdz1|1,tdz|0,5|2,tdz|0,1|4,tdz|2,tdz|tdz,0|tdz,cb
// A clause that runs into the next is TypeScript's TS7029 in submilli mode
// (INT-008, `noFallthroughCasesInSwitch`); `// @ts-ignore` above each one
// suppresses it, so the program runs as JavaScript runs it.
// The names of a `switch`'s clauses used outside their clause (INT-072,
// D-453): JavaScript's case block is one scope, so the case block's names
// are declared around the `switch`, each set where its declaration runs,
// and a use that may run before it throws `ReferenceError`; a function a
// clause declares exists from the case block's start.
function lets(x: number): string {
  switch (x) {
    case 0: let y: number | undefined = 3; return String(y);
    case 1: try { return String(y); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function fallthrough(x: number): number {
  let r = 0;
  switch (x) {
    // @ts-ignore
    case 0: let y: number | undefined = 3;
    case 1: try { r = y ?? -1; } catch (e) { r = -2; } break;
  }
  return r;
}
function closures(x: number): number {
  let f: () => number = () => 0;
  switch (x) {
    case 0: const k = 7; f = () => k; break;
    case 1: f = () => k; break;
  }
  try { return f(); } catch (e) { return -1; }
}
function functions(x: number): string {
  switch (x) {
    case 0: let y = 3; function g(): number { return y; } return String(g());
    case 1: try { return String(g()); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function enums(x: number): string {
  switch (x) {
    case 0: enum E { A = 1 } return String(E.A);
    case 1: try { return String(E.A); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function writes(x: number): string {
  let side = 0;
  switch (x) {
    case 0: let y = 3; y = 4; return String(y);
    case 1: try { y = (side = 1, 5); return "wrote"; } catch (e) { return (e instanceof ReferenceError ? "tdz" : "other") + side; }
  }
  return "none";
}
function patterns(x: number): string {
  switch (x) {
    case 0: const { a, b }: { a?: number; b?: number } = { a: 1, b: 2 }; return String(a);
    case 1: try { return String(b); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function hoisted(x: number): number {
  switch (x) {
    case 0: function g(): number { return 5; } return 0;
    case 1: return g();
  }
  return 9;
}
function mergedEnum(x: number): string {
  switch (x) {
    // @ts-ignore
    case 0: enum E { A = 1 }
    case 1: enum E { B = 2 } return String(E.B);
    case 2: try { return String(E.A); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function updates(x: number): string {
  let n = 0;
  switch (x) {
    case 0: let c = 0; c++; c += 1; n = c; break;
    case 1: try { const up = (): void => { c++; }; up(); } catch (e) { n = e instanceof ReferenceError ? 1 : 9; }
  }
  return String(x === 0 ? n - 2 : n);
}
function shorthand(x: number): string {
  switch (x) {
    case 0: const y: number | undefined = 4; return String(y);
    case 1: try { return String({ y }.y); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
  }
  return "none";
}
function mergedLater(x: number): string {
  try {
    switch (x) {
      // @ts-ignore
      case 0: enum E { A = 1 }
      case 1: enum E { B = 2 } return String(E.B);
    }
    return "none";
  } catch (e) {
    return e instanceof ReferenceError ? "tdz" : "other";
  }
}
function values(x: number): string {
  const run = (g: () => string): string => g();
  let r = "";
  try {
    switch (x) {
      // @ts-ignore
      case 0: r += run(() => String(n = 5) + String(--n) + String([n] = [7]));
      case 1: let n: number = 0; r += String(n); break;
    }
  } catch (e) {
    r += e instanceof ReferenceError ? "tdz" : "other";
  }
  return r;
}
function callee(x: number): string {
  const run = (g: () => string): string => g();
  let r = "";
  try {
    switch (x) {
      // @ts-ignore
      case 0: r += run(() => cb());
      case 1: const cb = (): string => "cb"; r += cb(); break;
    }
  } catch (e) {
    r += e instanceof ReferenceError ? "tdz" : "other";
  }
  return r;
}
function main(): string {
  return [
    lets(0) + "," + lets(1),
    fallthrough(0) + "," + fallthrough(1),
    closures(0) + "," + closures(1),
    functions(0) + "," + functions(1),
    enums(0) + "," + enums(1),
    writes(0) + "," + writes(1),
    patterns(0) + "," + patterns(1),
    hoisted(0) + "," + hoisted(1),
    mergedEnum(0) + "," + mergedEnum(2),
    updates(0) + "," + updates(1),
    shorthand(0) + "," + shorthand(1),
    mergedLater(0) + "," + mergedLater(1),
    values(0) + "," + values(1),
    callee(0) + "," + callee(1),
  ].join("|");
}
