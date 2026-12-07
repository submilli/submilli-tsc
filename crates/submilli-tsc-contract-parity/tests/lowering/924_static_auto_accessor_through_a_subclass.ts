// result: 0
// console: true
// console: true
// console: 1
// A static auto-accessor through a subclass (INT-130): its halves read and
// write `this`'s storage, which the subclass has none of, and JavaScript
// throws a `TypeError`.
class A { static accessor s = 1; }
class B extends A {}
function main(): number { try { console.log(B.s); } catch (e) { console.log(e instanceof TypeError); } try { B.s = 4; } catch (e) { console.log(e instanceof TypeError); } console.log(A.s); return 0; }
