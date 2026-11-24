// throws: TypeError
// A compound write through a non-null assertion of a value that is
// `undefined` (INT-023, I-195): the write reads the target through the
// assertion, which the run time checks and throws a `TypeError` at (the
// operator's O-42, row `non-null`); JavaScript writes `NaN`.
type O = { p?: number };
function bump(o: O): number {
  o.p! += 1;
  return o.p!;
}
function main(): number {
  return bump({});
}
