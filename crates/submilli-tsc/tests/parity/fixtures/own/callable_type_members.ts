// DIA-004 own fixture (P-0201): a function type with other members.
type Counter = { (step: number): number; total: number };
function use(count: Counter): number {
  return count(1) + count.total;
}
