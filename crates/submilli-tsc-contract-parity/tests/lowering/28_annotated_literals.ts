// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let state: string = "start";
function advance(): void {
  state = "done";
}
function main(): number {
  let local: string = "x";
  check(local === "x", 1);
  local = "y";
  check(local === "y", 2);
  check(state === "start", 3);
  advance();
  check(state === "done", 4);
  return failed;
}
