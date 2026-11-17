// result: 0
// `BigInt.fromString`, which the prelude declares (SUB-2202) and the back
// end runs as its intrinsic (INT-020): a decimal text's bigint, as
// JavaScript's `BigInt(s)` gives it.
interface Parser extends BigIntConstructor {}
function parse(p: Parser, s: string): bigint { return p.fromString(s); }
function main(): number {
  if (BigInt.fromString("12") !== 12n) return 1;
  if (BigInt.fromString("-98765432109876543210") !== -98765432109876543210n) return 2;
  if (parse(BigInt, "7") !== 7n) return 3;
  return 0;
}
