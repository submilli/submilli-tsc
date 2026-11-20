// throws: SyntaxError
// A default runs at the call, in the callee: one that throws ends the
// run there (INT-037).
function parsed(x: unknown = JSON.parse("{")): number {
  return 1;
}
function main(): number {
  parsed(1);
  return parsed();
}
