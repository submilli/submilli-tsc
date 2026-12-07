// result: 0
// console: 2 1
// console: 9 1
// console: set 3
// console: 7
// console: 7
// Auto-accessors over a base's (INT-130): a subclass's own storage, `super.x`
// of the base's halves, accessors over an auto-accessor.
class A { accessor x = 1; }
class B extends A { accessor x = 2; get base(): number { return super.x; } }
class C extends A { override get x(): number { return 7; } override set x(v: number) { console.log("set", v); } }
function main(): number { const b = new B(); console.log(b.x, b.base); b.x = 9; console.log(b.x, b.base); const c = new C(); c.x = 3; console.log(c.x); const a: A = c; console.log(a.x); return 0; }
