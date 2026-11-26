// throws: TypeError: 2
// A failing run after a member named by a key of one literal type
// (INT-080, I-270).
function main(): number {
  const k = "abs";
  throw new TypeError(String(Math[k](-2)));
}
