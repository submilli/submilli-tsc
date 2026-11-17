// result: 0
// The order of a write of a property or an element (INT-034): JavaScript
// evaluates the receiver, then the key, then reads the target (a compound
// or logical assignment, an update), then the right operand, then
// writes; each once.
type O = { p: number; q?: number };
let log = "";
const o: O = { p: 1 };
const ys = [5, 0];
function p(): number { return o.p; }
function q(): number | undefined { return o.q; }
function y0(): number { return ys[0]; }
function rec(): O { log += "r"; return o; }
function arr(): number[] { log += "a"; return ys; }
function key(): number { log += "k"; return 0; }
function val(v: number): number { log += "v" + o.p; return v; }
function main(): number {
  rec().p += val(2);
  if (log !== "rv1" || p() !== 3) return 1;
  log = "";
  arr()[key()] -= val(1);
  if (log !== "akv3" || y0() !== 4) return 2;
  log = "";
  const z = (arr()[key()] = val(9));
  if (log !== "akv3" || y0() !== 9 || z !== 9) return 3;
  log = "";
  arr()[key()]++;
  rec().p--;
  if (log !== "akr" || y0() !== 10 || p() !== 2) return 4;
  log = "";
  rec().q ??= val(6);
  rec().q ??= val(7);
  if (log !== "rv2r" || q() !== 6) return 5;
  log = "";
  o.p += (o.p = 10);
  if (p() !== 12) return 6;
  return 0;
}
