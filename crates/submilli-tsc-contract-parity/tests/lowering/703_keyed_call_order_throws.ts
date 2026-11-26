// throws: TypeError: rka4
// A failing run after a call by a key of one literal type that runs an
// effect (INT-080, I-270, review round 2).
let log = "";
function R<T>(v: T): T { log += "r"; return v; }
function K<T extends string>(k: T): T { log += "k"; return k; }
function A(n: number): number { log += "a"; return n; }
function obj(o: { v: number; m(x: number): number }): number { return R(o)[K("m")](A(1)); }
function main(): number {
  const r = obj({ v: 3, m(x: number): number { return x + 3; } });
  throw new TypeError(log + String(r));
}
