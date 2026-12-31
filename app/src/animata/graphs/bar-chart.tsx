"use client";
// Animata "Bar chart" (MIT). Changed: the bars stand from the start, Enter.tsx uncovers them.

import { useLayoutEffect, useRef, useState } from "react";

import { cn } from "@/lib/utils";

interface BarChartProps {
  /**
   * The items to display in the BarChart.
   */
  items: {
    progress: number;
    label: string;
    className?: string;
    containerClassName?: string;
  }[];

  /**
   * The height of the BarChart.
   */
  height?: number;

  className?: string;
}

export default function BarChart({ items, className, height: providedHeight }: BarChartProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [measuredHeight, setMeasuredHeight] = useState<number | undefined>();
  const height = providedHeight ?? measuredHeight ?? 12;

  useLayoutEffect(() => {
    if (providedHeight !== undefined || !containerRef.current) return;
    const node = containerRef.current;
    const updateHeight = () => setMeasuredHeight(node.offsetHeight);
    updateHeight();
    const observer = new ResizeObserver(updateHeight);
    observer.observe(node);
    return () => observer.disconnect();
  }, [providedHeight]);

  return (
    <div
      ref={containerRef}
      className={cn(
        "relative box-border flex min-h-4 w-full flex-wrap items-end gap-[2px] overflow-hidden",
        className,
      )}
      style={{ height }}
    >
      {items.map((item, index) => {
        const clampedProgress = Math.min(100, Math.max(0, item.progress));
        const barHeight = (clampedProgress / 100) * height;
        return (
          <div
            className={cn("flex h-full flex-1 flex-col-reverse", item.containerClassName)}
            key={`bar_${index}`}
            title={item.label}
          >
            <div style={{ height: barHeight }} className={item.className} />
          </div>
        );
      })}
    </div>
  );
}
