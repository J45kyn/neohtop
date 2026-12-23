/** What SortTable needs to know about a column. */
export interface Column<T> {
  id: string;
  label: string;
  /** What to sort by. */
  value: (item: T) => number | string | boolean | null;
  /** What to show; the value itself when left out. */
  text?: (item: T) => string;
  width?: number;
  /** Numbers start with the largest and stand on the right. */
  numeric?: boolean;
  /** Hidden until it is chosen by right-clicking a heading. */
  optional?: boolean;
  /** 0 to 1: how strongly to tint the cell, as Task Manager does for busy processes. */
  heat?: (item: T) => number;
  /** Shown under the heading, such as the total processor use. */
  total?: string;
}
export interface Row<T> {
  key: string;
  item: T;
  group?: string;
  children?: Row<T>[];
}
