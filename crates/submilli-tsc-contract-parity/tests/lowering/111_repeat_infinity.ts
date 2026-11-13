// throws: RangeError
// repeat of an infinite count is a RangeError, also of the empty string.
// The back end gave the empty string until `b13b1727` (row
// `repeat-infinity`, SUB-2257).
function main(): number {
  const s = "".repeat(Infinity);
  return s.length;
}
