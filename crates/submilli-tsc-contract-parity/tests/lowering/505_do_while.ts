// result: 0
// `do`…`while` (INT-022, D-359): the body runs before the condition is
// tested, once where it is false; `continue` goes to the test, `break`
// ends the loop; a body that is no block; the condition's effects run
// after each pass; a top-level `do`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let topPasses = 0;
do topPasses++; while (topPasses < 3);
function main(): number {
  check(topPasses === 3, 1);
  let once = 0;
  do {
    once++;
  } while (false);
  check(once === 1, 2);
  let n = 0;
  let seen = "";
  do {
    n++;
    if (n === 2) continue;
    if (n > 4) break;
    seen += n;
  } while (n < 10);
  check(seen === "134" && n === 5, 3);
  let log = "";
  let i = 0;
  do log += "b" + i; while ((log += "c", ++i < 2));
  check(log === "b0cb1c", 4);
  let outer = "";
  let a = 0;
  do {
    let b = 0;
    do {
      outer += String(a) + String(b);
      b++;
    } while (b < 2);
    a++;
  } while (a < 2);
  check(outer === "00011011", 5);
  return failed;
}
