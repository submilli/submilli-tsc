// result: 0
// A count on a class that JavaScript runs, and one past 32 bits (row
// `regexp-limits`, PRF-009). The pinned engine compiles neither: its program
// is over 1 MiB, its count is no 32-bit number (SUB-2849).
function main(): number {
  const bounded = /^[^,]{1,2000}$/;
  const unbounded = /a{4294967296}/;
  return bounded.test("a") && !unbounded.test("a") ? 0 : 1;
}
