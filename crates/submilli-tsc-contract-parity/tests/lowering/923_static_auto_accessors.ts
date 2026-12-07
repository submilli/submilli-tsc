// result: 0
// console: 5 6
// Static auto-accessors (INT-130): read, written and compounded through the
// class.
class A { static accessor s = 1; static bump(): number { return ++A.s; } }
function main(): number { A.s = A.s + 1; A.s += 3; console.log(A.s, A.bump()); return 0; }
