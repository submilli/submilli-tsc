// A read in a `??` condition's branch whose type is the one the variable had
// before the `??` (the initializer narrowed it): the `??` narrows it to
// nothing new.
function f(): number {
  const x: string | null = "ab";
  if (x ?? false) {
    return x.length;
  }
  return 0;
}
function main(): string {
  return String(f());
}
