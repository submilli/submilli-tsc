// result: 12|12|13|function
// `BigInt.fromString` called by a function read as a value, and read as a
// value itself (row `big-int-intrinsic-function-value`, SUB-2451, I-268:
// the module the back end emitted did not load until `e319ffe7`, INT-150's
// re-pin): JavaScript calls each through the value.
function g(s: string): bigint {
  return BigInt.fromString(s);
}
function through(f: (s: string) => bigint, s: string): string {
  return String(f(s));
}
function main(): string {
  const f = g;
  const own = BigInt.fromString;
  return [String(f("12")), String(own("12")), through(BigInt.fromString, "13"), typeof BigInt.fromString].join("|");
}
