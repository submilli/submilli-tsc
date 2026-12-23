// result: 1|2
// A method of the computed name `["constructor"]`, which JavaScript defines
// on the prototype beside the class's constructor (row
// `constructor-method-export`, SUB-2490, I-337: the module the back end
// emitted did not load until `e319ffe7`, INT-150's re-pin).
class C {
  v: number = 2;
  ["constructor"](): number {
    return 1;
  }
}
function main(): string {
  const c = new C();
  return [c.constructor(), c.v].join("|");
}
