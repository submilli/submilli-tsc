// throws: TypeError: function
// console: number
// A failing run through `typeof` of members read by a literal key through
// a `?.` that tests nothing (I-320, INT-025).
const c = { f: 1 };
function main(): number {
  console.log(typeof c?.["f"]);
  throw new TypeError(typeof c?.["toString"]);
}
