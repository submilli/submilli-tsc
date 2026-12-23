// result: 12
// `BigInt.fromString` of a spread argument (row
// `bigint-from-string-spread`, SUB-2431, I-227: the module the back end
// emitted did not load until `e319ffe7`, INT-150's re-pin).
function main(): string {
  const t: [string] = ["12"];
  return String(BigInt.fromString(...t));
}
