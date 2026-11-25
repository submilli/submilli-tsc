// result: function
// A spread of `console` copies its methods, which are its own enumerable
// properties in JavaScript. Upstream's back end at `d9907470` copies no
// `log`, `undefined` (SUB-2496; found by INT-054's review, round 2).
function main(): string {
  const c = { ...console };
  return String(typeof c.log);
}
