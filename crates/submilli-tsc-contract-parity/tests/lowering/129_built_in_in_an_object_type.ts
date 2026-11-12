// result: 3
// A string is a value of the object type `{ length: number }`:
// TypeScript's types are structural, and JavaScript passes it. (The back
// end at the pin moves it into the object type's slot by a cast that a
// string fails: an upstream defect, row `built-in-object-slot`.)
function size(of: { length: number }): number {
  return 3;
}
function main(): number {
  return size("abc");
}
