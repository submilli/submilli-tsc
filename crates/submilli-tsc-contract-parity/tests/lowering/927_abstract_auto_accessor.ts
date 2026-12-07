// result: 0
// console: 8
// console: 10
// An abstract auto-accessor implemented by a subclass's auto-accessor
// (INT-130).
abstract class A { abstract accessor x: number; twice(): number { return this.x * 2; } }
class B extends A { accessor x = 4; }
function main(): number { const b = new B(); console.log(b.twice()); b.x = 5; console.log(b.twice()); return 0; }
