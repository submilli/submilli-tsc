// throws: RangeError
// repeat of an infinite count is a RangeError, also of the empty string.
// Upstream defect, row `repeat-infinity`: the back end gives the empty
// string.
function main(): number {
  const s = "".repeat(Infinity);
  return s.length;
}
