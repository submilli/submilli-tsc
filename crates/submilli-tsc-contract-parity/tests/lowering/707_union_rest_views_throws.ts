// throws: TypeError: kny5
// A failing run after arguments of a union rest of no one member (INT-081,
// I-250, D-479), viewed as the union: evaluated in order, then the throw.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function g(...xs: ["x", number] | ["y", number]): string { return xs[0] + String(xs[1]); }
function main(): number {
  const k: "x" | "y" = Math.random() > 2 ? "x" : "y";
  const r = g(L("k", k), L("n", 5));
  throw new TypeError(logged() + r);
}
