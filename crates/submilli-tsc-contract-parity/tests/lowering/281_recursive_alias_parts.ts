// result: 0
// A part of an intersection that is a recursive alias's body is viewed as
// the body's member, the alias's back-edge in it (INT-031, review round
// 6), read, called and decided by the value.
type R = R[] & { e?: number };
type N = (N | number)[] & { e?: number };
interface Node2 { e?: number }
type M = Node2 & M[];
function len(r: R): number { return r.length; }
function find(r: R): number { return r.indexOf(r); }
function at(r: N, i: number): N | number { return r[i]; }
function size(r: M): number { return r.length; }
function either(r: R | string): number { return r.length; }
function main(): number {
  const r: R = [];
  if (len(r) !== 0 || find(r) !== -1) return 1;
  const n: N = [3];
  if (at(n, 0) !== 3) return 2;
  const m: M = [];
  if (size(m) !== 0) return 3;
  if (either(r) !== 0 || either("ab") !== 2) return 4;
  return 0;
}
