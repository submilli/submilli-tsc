import { Counter } from "@test/counter";

export function bump(): number {
  Counter.count += 2;
  Counter.count++;
  return Counter.count;
}

export function rename(name: string): string {
  Counter.label = name;
  return Counter.label;
}
