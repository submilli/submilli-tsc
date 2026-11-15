// result: {"value":[0,"a"],"done":false}
// An iterator's result has its keys in the order JavaScript gives them,
// `value` before `done`. (Until `3f7ba121`, SUB-2168, the back end wrote
// them sorted: row `sorted-keys`.)
function main(): string {
  const step = "a,b".split(",").entries().next();
  return JSON.stringify(step);
}
