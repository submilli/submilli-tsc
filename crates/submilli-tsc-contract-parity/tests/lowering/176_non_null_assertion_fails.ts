// throws: TypeError
// `x!` on `null` (INT-006): the runtime checks the assertion and throws
// a `TypeError` (the operator's O-42, row `non-null`). JavaScript throws
// a `TypeError` here too, at the member read.
function len(s: string | null): number {
  return s!.length;
}
function main(): number {
  return len(null);
}
