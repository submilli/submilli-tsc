// throws: RangeError
// console: finally
// An error no typed catch clause binds (row `typed-multi-catch`, O-96,
// PRF-012) leaves the `try` after its `finally` runs.
function main(): number {
  try {
    throw new RangeError("unmatched");
  } catch (e: TypeError) {
    console.log("type");
  } catch (e: SyntaxError) {
    console.log("syntax");
  } finally {
    console.log("finally");
  }
  return 0;
}
