// result: 2
// A built-in method an array holds at a script's interface, called as the
// interface's method (I-271's program (b)): JavaScript runs `Array#push`
// on the array, which gives the new length, `2`. Upstream's back end at
// `d9907470` threw `TypeError: Invalid method argument` (SUB-2452, fixed
// at `465e9495`).
interface HasPush {
  push(x: number): number;
}
function main(): number {
  const h: HasPush = [1];
  return h.push(2);
}
