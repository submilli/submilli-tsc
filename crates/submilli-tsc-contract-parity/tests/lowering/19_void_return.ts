// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
let total = 0
function add(n: number): void {
  if (n < 0) {
    return
  }
  total = total + n
  return
}
function main(): number {
  add(4)
  check(total === 4, 1)
  add(-3)
  check(total === 4, 2)
  add(2)
  check(total === 6, 3)
  return failed
}
