import { Item } from "./item";
export class L<T> {
  value: T;
  next: Item<L<T>> | null = null;
  constructor(v: T) {
    this.value = v;
  }
}
