import { ref, watch, type Ref } from "vue";

export function useDelayedLoading(pending: Ref<boolean>) {
  const visible = ref(false);
  watch(
    pending,
    (loading, _, onCleanup) => {
      visible.value = false;
      if (!loading) return;
      const timer = setTimeout(() => (visible.value = true), 200);
      onCleanup(() => clearTimeout(timer));
    },
    { immediate: true },
  );
  return visible;
}
