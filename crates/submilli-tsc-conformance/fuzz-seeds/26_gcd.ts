// result: 6
function gcd(a: number, b: number): number {
  while (b > 0) {
    const r = a - b * ((a / b) | 0)
    a = b
    b = r
  }
  return a
}
function main(): number {
  return gcd(48, 18)
}
