// result: 0
// The comma and `void` (INT-020, row `comma`): each operand evaluated in
// order for its effect, the comma's value its last operand's, `void`'s
// `undefined`.
let count = 0;
function bump(): number { count = count + 1; return count; }
function read(): number { return count; }
function main(): number {
  const a = (bump(), bump(), 7); if (a !== 7 || read() !== 2) return 1;
  const u = void bump(); if (u !== undefined || read() !== 3) return 2;
  const s = (bump(), "s"); if (s !== "s" || read() !== 4) return 3;
  let x = 0;
  const y = (x = 2, x + 1); if (y !== 3) return 4;
  if (void 0 !== undefined) return 5;
  return 0;
}
