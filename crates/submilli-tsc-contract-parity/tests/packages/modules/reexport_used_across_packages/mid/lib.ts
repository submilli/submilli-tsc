import { double } from "@t/base";

export { double };

export function quad(n: number): number {
  return double(double(n));
}
