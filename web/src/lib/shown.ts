import { type RefObject, useEffect, useRef } from "react";

/** True while the component is on the page. What a slow answer may do depends on it. */
export function useShown(): RefObject<boolean> {
  const shown = useRef(false);
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);
  return shown;
}
