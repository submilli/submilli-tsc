// result: 1
// A value of a `Record<string, undefined>` (row `undefined-dictionary`):
// JavaScript reads it as `undefined`. The back end does not compile it (SUB-2830).
function nothing(): undefined {
  return undefined;
}
function main(): number {
  const held: Record<string, undefined> = { a: nothing() };
  return held["a"] === undefined ? 1 : 0;
}
