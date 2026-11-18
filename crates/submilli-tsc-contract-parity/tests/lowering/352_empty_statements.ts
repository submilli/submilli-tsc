// result: 0
// Empty statements (INT-021): `;` after a block, after a nested function,
// alone, as a loop's body and at the top level runs nothing.
;
let calls = 0;;
function next(): boolean {
  calls = calls + 1;
  return calls < 3;
}
function main(): number {
  let n = 0;
  if (n === 0) {
    n = 1;
  };
  function one(): number {
    return 1;
  };
  ;
  while (next()) ;
  return n + one() === 2 && calls === 3 ? 0 : 1;
}
