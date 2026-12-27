import { Item } from "./item";
export class N<T> {
  value: T;
  next: Item<N<T>> | null = null;
  constructor(v: T) {
    this.value = v;
  }
}
