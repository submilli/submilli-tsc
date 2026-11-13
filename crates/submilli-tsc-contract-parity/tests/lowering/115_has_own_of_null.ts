// throws: TypeError
// Object.hasOwn of `null` is a TypeError: `null` has no properties, own or
// not. The back end threw an `Error` until `b13b1727` (row `has-own-null`,
// SUB-2260).
function main(): string {
  return String(Object.hasOwn(JSON.parse("null"), "a"));
}
