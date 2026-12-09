// result: 0
// INT-142's rust review, round 3: a generic closure typed by the signature
// of the generic function, method or closure it is in names its own type
// parameter apart from the enclosing one's (I-676, D-787), and runs.
function k<T>(x: T): T { const h: typeof k = (y) => y; return h(x); }
class C { m<T>(x: T): T { const h: C["m"] = (y) => y; return h(x); } }
function viaAlias<T>(x: T): T { const h: ViaAlias = (y) => y; return h(x); }
type ViaAlias = typeof viaAlias;
const arrow = <T>(x: T): T => { const h: typeof arrow = (y) => y; return h(x); };
function main(): number {
  let failures = 0;
  if (k(4) !== 4) failures++;
  if (new C().m("s") !== "s") failures++;
  if (viaAlias(true) !== true) failures++;
  if (arrow(7) !== 7) failures++;
  return failures;
}
