// throws: TypeError: ab2
// A failing run after a generic function's call into a rest parameter of
// a union (INT-081, I-250, D-479): the arguments in order, then the throw.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function g<T>(...xs: [T] | [T, T]): number { return xs.length; }
function main(): number {
  const r = g(L("a", 1), L("b", 2));
  throw new TypeError(logged() + String(r));
}
