import React, { useEffect, useRef } from 'react';

export interface AudioMeterLevel {
  rms: number;
  peak: number;
  active: boolean;
}

interface AudioMeterProps {
  levelRef: React.MutableRefObject<AudioMeterLevel>;
  reducedPowerMode?: boolean;
  bars?: number;
  height?: number;
  className?: string;
}

export const AudioMeter: React.FC<AudioMeterProps> = ({
  levelRef,
  reducedPowerMode = false,
  bars = 24,
  height = 36,
  className = '',
}) => {
  const barRefs = useRef<(HTMLDivElement | null)[]>([]);

  useEffect(() => {
    let rafId = 0;
    let lastDraw = 0;

    const tick = (now: number) => {
      if (document.hidden || reducedPowerMode) {
        if (now - lastDraw < 150) {
          rafId = requestAnimationFrame(tick);
          return;
        }
      }
      lastDraw = now;

      const { rms, peak, active } = levelRef.current;
      const normalizedRms = Math.min(1, Math.max(0.04, rms * 3.2));
      const normalizedPeak = Math.min(1, Math.max(0.06, peak * 2.2));

      for (let i = 0; i < bars; i++) {
        const el = barRefs.current[i];
        if (!el) continue;
        const centerDist = Math.abs(i - (bars - 1) / 2) / ((bars - 1) / 2);
        const envelope = 1 - centerDist * 0.55;
        const jitter = 0.85 + 0.3 * Math.sin(now * 0.012 + i * 0.7);
        const scale = active
          ? Math.min(1, Math.max(0.08, (i === bars - 1 ? normalizedPeak : normalizedRms) * envelope * jitter))
          : 0.08;

        el.style.transform = `scaleY(${scale.toFixed(3)})`;
        el.style.opacity = active ? '1' : '0.4';
      }

      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [bars, levelRef, reducedPowerMode]);

  return (
    <div
      className={`flex items-end gap-1 select-none ${className}`}
      style={{ height }}
      aria-label="Audio signal meter"
    >
      {Array.from({ length: bars }).map((_, idx) => (
        <div
          key={idx}
          ref={(el) => {
            barRefs.current[idx] = el;
          }}
          className="flex-1 h-full origin-bottom rounded-full bg-gradient-to-t from-indigo-500 to-violet-400 will-change-transform"
          style={{ transform: 'scaleY(0.08)', opacity: 0.4 }}
        />
      ))}
    </div>
  );
};
