import { helper as otherHelper } from "./other";

export { double as twice, double } from "./math";

function helper(): number {
  return 1;
}

const base: number = 40;

export { base as start };

export function both(): number {
  return helper() + otherHelper();
}
