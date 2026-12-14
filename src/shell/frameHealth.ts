export const SLOW_MEDIAN_MS = 50;
export const MIN_DELTAS = 4;
export const DEGRADED_STREAK = 3;

export type Verdict = 'smooth' | 'slow' | 'unknown';

export interface Span {
  startTime: number;
  duration: number;
}

export interface TransitionSample {
  /** 相邻 rAF 时间戳之差 */
  deltas: readonly number[];
  start: number;
  end: number;
  longTasks: readonly Span[];
}

function median(values: readonly number[]): number {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[sorted.length >> 1];
}

export function judgeTransition(sample: TransitionSample): { verdict: Verdict; medianMs: number } {
  // 首帧含过渡起始开销 不计
  const deltas = sample.deltas.slice(1);
  const medianMs = median(deltas);
  if (deltas.length < MIN_DELTAS) return { verdict: 'unknown', medianMs };
  const jsBusy = sample.longTasks.some(
    (t) => t.startTime < sample.end && t.startTime + t.duration > sample.start
  );
  if (jsBusy) return { verdict: 'unknown', medianMs };
  return { verdict: medianMs > SLOW_MEDIAN_MS ? 'slow' : 'smooth', medianMs };
}

export function nextStreak(streak: number, verdict: Verdict): number {
  if (verdict === 'slow') return streak + 1;
  if (verdict === 'smooth') return 0;
  return streak;
}
