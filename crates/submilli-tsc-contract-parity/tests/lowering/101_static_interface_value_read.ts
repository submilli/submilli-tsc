// result: 0
// A function of the script held at the type `BooleanConstructor`, read as
// a value: String of it is a text (the function's; what the text is is
// script 89's). The back end's codegen rejected the read until `b13b1727`
// ("a static binding read as a value has a recorded tag"; row
// `static-interface-value`, SUB-2252).
function never(v: unknown): boolean {
  return false;
}
const held: BooleanConstructor = never;
function main(): number {
  if (String(held).length > 0) {
    return 0;
  }
  return 1;
}
