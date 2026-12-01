// result: 0
// A spread of a class's instance copies its own fields, not its methods.
// Row `spread-class-methods` (I-478): the back end's `in` on the copy
// answers from the class's prototype (SUB-2578).
class K { a = 1; m(): number { return 9; } }
function main(): number {
  const r = { ...new K() };
  return "m" in r ? 1 : 0;
}
