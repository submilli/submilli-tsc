// result: 6765
function fib(n: number): number {
  let a = 0
  let b = 1
  let i = 0
  while (i < n) {
    const next = a + b
    a = b
    b = next
    i = i + 1
  }
  return a
}
function main(): number {
  return fib(20)
}
