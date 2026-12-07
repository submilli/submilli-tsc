// result: 0
// console: 50
// An auto-accessor's halves called through `super` (INT-130).
class A { accessor x = 1; }
class B extends A { override get x(): number { return super.x * 10; } override set x(v: number) { super.x = v + 1; } }
function main(): number { const b = new B(); b.x = 4; console.log(b.x); return 0; }
