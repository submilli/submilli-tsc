// throws: RangeError: at 1
// An error of the mapping function, through the value of `Array.from`.
function main(): string {
  const from = Array.from;
  return from([1, 2], (n): number => {
    throw new RangeError(`at ${n}`);
  }).join();
}
