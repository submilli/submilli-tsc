// throws: SyntaxError
// console: a
// A tagged template one of whose substitutions throws (INT-045): the
// substitutions before it are evaluated, those after it and the tag's
// call are not.
function never(s: readonly string[], ...v: unknown[]): number {
  console.log("called");
  return 0;
}
function a(): number {
  console.log("a");
  return 1;
}
function c(): number {
  console.log("c");
  return 3;
}
function main(): number {
  return never`${a()}${JSON.parse("{")}${c()}`;
}
