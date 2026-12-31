export type { area } from "@t/base";
export type { origin, Unit } from "./points";
function side(n: number): string {
  return `side ${n}`;
}
export type { side };
export { side as edge };
