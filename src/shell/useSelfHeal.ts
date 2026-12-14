import { computed, onUnmounted, ref, watch } from 'vue';
import { windowApi } from '@/platform/window';
import { animationsSettled } from '@/ui/animations';
import { DEGRADED_STREAK, MIN_DELTAS, judgeTransition, nextStreak, type Span } from './frameHealth';

const SAMPLE_MS = 800;
const SAMPLE_CAP_MS = 3000;
const RELOAD_GRACE_MS = 2000;
const LONG_TASK_KEEP = 32;

interface SelfHealOptions {
  /** 值变化即岛开始过渡 */
  transition(): unknown;
  idle(): boolean;
  getIslandEl(): Element | null;
}

const delay = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

export function useSelfHeal(options: SelfHealOptions) {
  const advice = ref<string | null>(null);
  const longTasks: Span[] = [];
  let streak = 0;
  let sampling = false;

  const observer = new PerformanceObserver((list) => {
    longTasks.push(...list.getEntries());
    longTasks.splice(0, longTasks.length - LONG_TASK_KEEP);
  });
  observer.observe({ type: 'longtask' });

  async function sample() {
    if (sampling || document.hidden) return;
    sampling = true;
    const deltas: number[] = [];
    let last = 0;
    let raf = 0;
    let enough = () => {};
    const enoughFrames = new Promise<void>((resolve) => (enough = resolve));
    const frame = (ts: number) => {
      if (last) deltas.push(ts - last);
      last = ts;
      if (deltas.length > MIN_DELTAS) enough();
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    const start = performance.now();
    await Promise.all([
      animationsSettled(options.getIslandEl()?.getAnimations() ?? []),
      delay(SAMPLE_MS),
      Promise.race([enoughFrames, delay(SAMPLE_CAP_MS)]),
    ]);
    cancelAnimationFrame(raf);
    sampling = false;
    if (document.hidden) return;

    const { verdict, medianMs } = judgeTransition({ deltas, start, end: performance.now(), longTasks });
    streak = nextStreak(streak, verdict);
    if (streak < DEGRADED_STREAK) return;
    streak = 0;
    advice.value ??= `过渡帧间隔中位 ${Math.round(medianMs)}ms 连续 ${DEGRADED_STREAK} 次`;
  }

  watch(options.transition, () => void sample(), { flush: 'post' });

  void windowApi
    .reloadAdvice()
    .then((reason) => {
      if (reason) advice.value ??= reason;
    })
    .catch(() => {});
  windowApi.onReloadAdvised((reason) => (advice.value ??= reason));

  const ready = computed(() => advice.value !== null && options.idle());
  let readyToken = 0;

  watch(ready, async (ok) => {
    const token = ++readyToken;
    if (!ok) return;
    await animationsSettled(options.getIslandEl()?.getAnimations() ?? []);
    await delay(RELOAD_GRACE_MS);
    if (token !== readyToken || !ready.value) return;
    const reason = advice.value!;
    advice.value = null;
    await windowApi.reload(reason).catch(() => {});
  });

  onUnmounted(() => {
    readyToken++;
    observer.disconnect();
  });
}
