// result: 5
// A checked cast to a bigint literal type of a value of it (O-40): the
// value passes. The back end at the contract pin has no structural test
// of a bigint literal and throws, which the `catch` gives as 7: an
// upstream defect (I-305, SUB-2464, row `cast-bigint-literal`), held by
// the ledger.
function main(): number {
  const u: unknown = 5n;
  try {
    const v = u as 5n;
    return Number(v);
  } catch {
    return 7;
  }
}
