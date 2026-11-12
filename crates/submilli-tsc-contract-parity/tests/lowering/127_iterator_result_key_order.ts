// result: {"value":[0,"a"],"done":false}
// An iterator's result has its keys in the order JavaScript gives them,
// `value` before `done`. (The back end at the pin writes an object's
// keys sorted: an upstream defect, row `sorted-keys`.)
function main(): string {
  const step = "a,b".split(",").entries().next();
  return JSON.stringify(step);
}
