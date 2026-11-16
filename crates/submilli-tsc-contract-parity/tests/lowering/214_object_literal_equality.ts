// result: 0
// `===` on values of object and array literals (INT-019) is the runtime's
// structural equality, the operator's O-125 (row `structural-equality`):
// two literals of equal fields are equal, where JavaScript compares them
// by identity. (So checks 1 and 3 state the runtime's result, not node's:
// the one difference the row approves.)
function main(): number {
  const a = { x: 1, y: "s" };
  const b = { x: 1, y: "s" };
  if (!(a === b)) return 1;
  const c = { x: 2, y: "s" };
  if (a === c) return 2;
  const xs = [1, 2];
  const ys = [1, 2];
  if (!(xs === ys)) return 3;
  const same = a;
  if (!(same === a)) return 4;
  return 0;
}
