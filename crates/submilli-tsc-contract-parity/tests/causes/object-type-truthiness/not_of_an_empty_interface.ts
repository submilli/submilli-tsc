// result: true
// sites: 8
// `!e` with `e` of an interface of no member, which is no `{}` to the pin's
// facts, at `0`.
// Row `object-type-truthiness` of docs/divergences.md §7: the back end runs it otherwise.
interface E {}
function f(e: E): string {
  return String(!e);
}
function main(): string {
  return f(0);
}
