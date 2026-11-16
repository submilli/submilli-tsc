// result: 0
// A member of an interface read by an element access, as by its property
// access, and an element of an interface of the global scope with an
// index signature (INT-030).
function main(): number {
  const s = "abcd";
  if (s["length"] !== 4) return 1;
  const xs = [1, 2, 3];
  if (xs["length"] !== 3) return 2;
  const u = new Uint8Array([5, 6]);
  if (u[0] + u[1] !== 11) return 3;
  const m = new RegExp("(a)(b)").exec("xab");
  if (m === null) return 4;
  if (m[1] !== "a" || m[2] !== "b") return 5;
  return 0;
}
