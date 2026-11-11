// result: 0
// A function of the script held at the type `BooleanConstructor`, read
// as a value: String of it is a text (the function's; what the text is
// is script 89's). Upstream defect, row `static-interface-value`: the
// back end's codegen rejects the read ("a static binding read as a value
// has a recorded tag").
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
