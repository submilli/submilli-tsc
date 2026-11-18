// result: 0
// A string held at an object type it is a value of (D-234) reads
// `undefined` for a member it lacks, as JavaScript does (INT-030, review
// round 8). Until `00c48549` (INT-041's re-pin) the back end trapped
// where the string entered the place (SUB-2263, row
// `built-in-object-slot`).
type W = { Infinity?: number; length: number };
function inf(w: W): number { return w.Infinity ?? w.length; }
function main(): number {
  if (inf("abcd") !== 4) return 1;
  return 0;
}
