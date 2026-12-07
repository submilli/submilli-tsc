// result: 0
// console: 1
// console: true
// A static auto-accessor read through `this` of a static method called
// through its class and through a subclass (INT-130).
class A { static accessor s = 1; static get(): number { return this.s; } }
class B extends A {}
function main(): number { console.log(A.get()); try { console.log(B.get()); } catch (e) { console.log(e instanceof TypeError); } return 0; }
