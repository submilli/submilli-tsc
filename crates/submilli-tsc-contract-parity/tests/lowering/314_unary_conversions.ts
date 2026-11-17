// result: 0
// Unary `+` and `~` of a string (INT-020): JavaScript's ToNumber and
// ToNumeric of the operand.
function main(): number {
  const s = "3";
  if (+s !== 3) return 1;
  if (~s !== -4) return 2;
  if (!Number.isNaN(+"x")) return 3;
  if (+"" !== 0 || +" 12 " !== 12) return 4;
  return 0;
}
