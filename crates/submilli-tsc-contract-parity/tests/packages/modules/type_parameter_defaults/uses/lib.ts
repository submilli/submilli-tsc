import { Pair, first } from "@test/defaults";
import type { Box } from "@test/defaults";

export function label(box: Box): string {
  return box.value + "!";
}

export function total(pair: Pair): number {
  return pair.a + pair.b;
}

export function head(xs: number[]): number {
  return first(xs) ?? 0;
}
