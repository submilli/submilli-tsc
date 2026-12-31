import { scale, sizes } from "./values";

export type { scale, sizes } from "./values";
export type * from "./more";
export { scale as resize } from "./values";

type Mode = { fast: boolean };
const Mode: Mode = { fast: true };
export type { Mode };

export function apply(f: typeof scale, n: number): number {
  return f(n, sizes.small) + (Mode.fast ? 0 : 100);
}
