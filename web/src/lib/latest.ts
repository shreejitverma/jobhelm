import { type RefObject, useLayoutEffect, useRef } from "react";

/** The value as it is now, for work that started earlier, such as a save that took a while. */
export function useLatest<T>(value: T): RefObject<T> {
  const latest = useRef(value);
  useLayoutEffect(() => {
    latest.current = value;
  });
  return latest;
}
