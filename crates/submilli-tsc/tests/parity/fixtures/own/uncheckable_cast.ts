// DIA-004 own fixture (P-0517): casts to types no value shows at run time.
const parsed: unknown = JSON.parse("{}");
const run = parsed as () => void;
function part<T>(value: unknown): number {
  const held = value as Partial<T>;
  return held === value ? 1 : 0;
}
