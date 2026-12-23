// result: 5
// A checked cast to a bigint literal type of a value of it (O-40): the
// value passes. The back end had no structural test of a bigint
// literal and threw until `e319ffe7`, which the `catch` gave as 7 (I-305,
// SUB-2464, row `cast-bigint-literal`).
function main(): number {
  const u: unknown = 5n;
  try {
    const v = u as 5n;
    return Number(v);
  } catch {
    return 7;
  }
}
