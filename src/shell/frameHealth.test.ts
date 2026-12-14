import { describe, expect, it } from 'vitest';
import { DEGRADED_STREAK, judgeTransition, nextStreak, type Span, type Verdict } from './frameHealth';

function sample(deltas: number[], longTasks: Span[] = []) {
  const end = deltas.reduce((a, b) => a + b, 0);
  return { deltas, start: 0, end, longTasks };
}

const frames = (ms: number, n: number) => Array.from({ length: n }, () => ms);

function streakOf(verdicts: Verdict[]): number {
  return verdicts.reduce(nextStreak, 0);
}

describe('judgeTransition', () => {
  it('normal 60Hz is smooth', () => {
    expect(judgeTransition(sample(frames(16.7, 48))).verdict).toBe('smooth');
  });

  it('degraded compositor is slow', () => {
    const r = judgeTransition(sample([16.7, ...frames(120, 7)]));
    expect(r.verdict).toBe('slow');
    expect(r.medianMs).toBe(120);
  });

  it('slow frames during a JS long task are inconclusive', () => {
    const r = judgeTransition(sample(frames(80, 10), [{ startTime: 100, duration: 300 }]));
    expect(r.verdict).toBe('unknown');
  });

  it('long task outside the window is ignored', () => {
    const r = judgeTransition(sample(frames(80, 10), [{ startTime: -500, duration: 200 }]));
    expect(r.verdict).toBe('slow');
  });

  it('a single hitch does not make a transition slow', () => {
    expect(judgeTransition(sample([...frames(16.7, 20), 300, ...frames(16.7, 20)])).verdict).toBe('smooth');
  });

  it('too few frames are inconclusive', () => {
    expect(judgeTransition(sample(frames(16.7, 3))).verdict).toBe('unknown');
  });

  it('severe degradation over a long enough window is slow', () => {
    expect(judgeTransition(sample(frames(250, 6))).verdict).toBe('slow');
  });

  it('first delta is dropped', () => {
    expect(judgeTransition(sample([400, ...frames(16.7, 10)])).medianMs).toBeCloseTo(16.7);
  });
});

describe('nextStreak', () => {
  it('degraded after consecutive slow transitions', () => {
    expect(streakOf(Array<Verdict>(DEGRADED_STREAK).fill('slow'))).toBe(DEGRADED_STREAK);
  });

  it('smooth transition resets the streak', () => {
    expect(streakOf(['slow', 'slow', 'smooth', 'slow'])).toBe(1);
  });

  it('inconclusive transition keeps the streak', () => {
    expect(streakOf(['slow', 'unknown', 'slow'])).toBe(2);
  });
});
