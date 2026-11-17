// result: 0
// `+` and `+=` of a string and a value that may hold an object (INT-020's
// review, D-275): JavaScript converts the value by ToPrimitive, which runs
// an own `valueOf`, then ToString; a template converts by ToString alone.
// Each failing check is printed. The back end at the pin makes a module
// that does not load (SUB-2376, in the ledger).
interface V { valueOf(): number; }
function one(): number { return 1; }
function check(ok: boolean, label: string): number { if (!ok) { console.log(label); return 1; } return 0; }
function main(): number {
  const v: V = { valueOf: one };
  const o = { k: 1 };
  const xs = [1, 2];
  const u: unknown = 3;
  let s = "a";
  s += v;
  let failed = 0;
  failed = failed + check(s === "a1", "+= of an own valueOf");
  failed = failed + check("b" + v === "b1", "+ of an own valueOf");
  failed = failed + check(`${v}` === "[object Object]", "a template of it");
  failed = failed + check("c" + o === "c[object Object]", "+ of an object");
  failed = failed + check("d" + xs === "d1,2", "+ of an array");
  failed = failed + check("e" + u === "e3", "+ of unknown");
  return failed;
}
