// result: 0
// console: 1 b
// console: 5
// Auto-accessors read and written through a union of classes (INT-130).
class A { accessor x = 1; }
class B { accessor x = "b"; }
function read(o: A | B): string { return String(o.x); }
function main(): number { console.log(read(new A()), read(new B())); const o: A | B = new A(); o.x = 5; console.log(read(o)); return 0; }
