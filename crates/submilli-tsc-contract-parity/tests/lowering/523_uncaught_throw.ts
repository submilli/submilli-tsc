// throws: RangeError: out
// console: try
// console: finally
// A `throw` no catch clause takes (INT-056): the run fails with it after
// the `finally` on its way runs.
function fail(): number {
  try {
    console.log("try");
    throw new RangeError("out");
  } finally {
    console.log("finally");
  }
}
function main(): number {
  return fail();
}
