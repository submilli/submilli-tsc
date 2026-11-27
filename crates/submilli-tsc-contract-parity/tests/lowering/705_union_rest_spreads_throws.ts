// throws: TypeError: abc3
// A failing run after a spread into a rest parameter of a union (INT-081,
// I-250, D-479): the arguments evaluated in order, then the throw.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function f(n: number, ...xs: [number, number] | [string]): number { return n + xs.length; }
function main(): number {
  const t: [number, number] = [1, 2];
  const r = f(L("a", 1), ...L("b", t));
  L("c", 0);
  throw new TypeError(logged() + String(r));
}
