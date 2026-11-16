// result: 0
// console: {"b":1,"a":2}
// JSON.stringify writes an object literal's keys in the order the literal
// wrote them (INT-019). Upstream defect, row `sorted-keys` (SUB-2168): the
// back end writes them sorted by name.
function main(): number {
  console.log(JSON.stringify({ b: 1, a: 2 }));
  return 0;
}
