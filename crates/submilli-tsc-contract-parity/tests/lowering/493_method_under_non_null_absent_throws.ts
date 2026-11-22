// throws: TypeError
// console: before
// The field `x.toFixed!` asserts present is absent (I-211, INT-052): the
// assertion throws `TypeError` before the arguments run (O-42).
type Fixed = { toFixed?: (n: number) => string };
function argument(): number {
  console.log("argument");
  return 1;
}
function fixed(x: number | Fixed): string {
  console.log("before");
  return x.toFixed!(argument());
}
function main(): string {
  return fixed({});
}
