import { twice, Counter } from "@test/base";
import type { Named } from "@test/base";
import { label } from "./format";

export function quadruple(n: number): number {
  return twice(twice(n));
}

export function counter(name: string): Counter {
  return new Counter(label(name));
}

export function nameOf(named: Named): string {
  return label(named.name);
}
