// result: 0
// console: 7 st 0 true
// Auto-accessors (INT-130, D-427): read, written, compounded and updated
// through their halves over a private storage, which is no key of the
// instance; the property is `in` it.
class A { accessor x: number = 3; accessor y = "s";}
function main(): number { const a = new A(); a.x = a.x + 1; a.x += 2; a.x++; a.y += "t"; console.log(a.x, a.y, Object.keys(a).length, "x" in a); return 0; }
