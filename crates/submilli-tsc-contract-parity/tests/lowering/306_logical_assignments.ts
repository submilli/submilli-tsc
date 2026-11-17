// result: 0
// Logical assignments of locals and globals (INT-020): the operator on
// the target's read and the value, the value evaluated only where the
// operator takes it.
let calls = 0;
function v(n: number): number { calls = calls + 1; return n; }
let gl: string | undefined = undefined;
function count(): number { return calls; }
function main(): number {
  let a: number | undefined = undefined;
  a ??= v(5); if (a !== 5 || count() !== 1) return 1;
  a ??= v(6); if (a !== 5 || count() !== 1) return 2;
  let b = "";
  b ||= "x"; if (b !== "x") return 3;
  b ||= "y"; if (b !== "x") return 4;
  let c = 1;
  c &&= v(0); if (c !== 0 || count() !== 2) return 5;
  c &&= v(9); if (c !== 0 || count() !== 2) return 6;
  const r = (b ||= "z"); if (r !== "x") return 7;
  const q = (a ??= 1); if (q !== 5) return 8;
  gl ??= "g"; if (gl !== "g") return 9;
  let o: { k: number } = { k: 1 };
  o ||= { k: 2 }; if (o.k !== 1) return 10;
  return 0;
}
