// result: false true
// A brand check of an instance's private field (`#b in this`) in a field
// initializer before the field is defined (INT-130, the behavior review's
// round 2; TypeScript reports nothing, TS2729 being of reads): JavaScript
// gives `false`, the object has no such private name yet; after it,
// `true`. The contract has no state of an object whose fields are not
// all defined (I-576, SUB-2618).
class A {
  early: boolean = #b in this;
  #b = 1;
  late: boolean = #b in this;
}
function main(): string {
  const a = new A();
  return `${a.early} ${a.late}`;
}
