function double(n: number): number {
  return n * 2;
}

let count: number = 1;

export function step(): void {
  count = count + 1;
}

function identity<T>(value: T): T {
  return value;
}

const table: string[] = ["a"];

export { double, double as twice, count, count as live, identity, identity as same, table, table as list };
