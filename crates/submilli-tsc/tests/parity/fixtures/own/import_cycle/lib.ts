// DIA-004 own fixture (P-0549): two modules that import each other.
import { b } from "./b";
export function a(): number {
  return b();
}
