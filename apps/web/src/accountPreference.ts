import { computed, onMounted, onBeforeUnmount, ref, shallowRef } from "vue";
import { api, ApiError, type Preference, type PreferenceKey } from "./api";

export function readLegacy<T>(
  key: string,
  parse: (raw: string) => T | null,
): T | null {
  try {
    const raw = localStorage.getItem(key);
    return raw === null || localStorage.getItem(`${key}.imported-v1`)
      ? null
      : parse(raw);
  } catch {
    return null;
  }
}

export function useAccountPreference<T>({
  key,
  legacyKey,
  legacy: original,
  initial,
  merge,
  loadOnMount = true,
}: {
  key: PreferenceKey;
  legacyKey: string;
  legacy: T | null;
  initial: T;
  merge: (account: T, browser: T) => T | null;
  loadOnMount?: boolean;
}) {
  let legacy = original;
  const value = shallowRef<T>(legacy ?? initial);
  const version = ref<number>();
  const busy = ref(false);
  const conflict = ref(false);
  const error = ref("");
  const ready = computed(
    () =>
      version.value !== undefined &&
      !busy.value &&
      !conflict.value &&
      !error.value,
  );

  function apply(snapshot: Preference<T>) {
    version.value = snapshot.version;
    value.value = snapshot.value ?? initial;
  }

  function markImported() {
    legacy = null;
    conflict.value = false;
    try {
      localStorage.setItem(`${legacyKey}.imported-v1`, "1");
    } catch {
      // The preserved legacy data can still be compared on the next load.
    }
  }

  function failed(reason: unknown) {
    error.value =
      reason instanceof ApiError && reason.status === 409
        ? "다른 기기에서 설정이 변경됐습니다. 다시 불러와 주세요."
        : "계정 설정을 동기화하지 못했습니다. 다시 시도해 주세요.";
  }

  async function refresh(signal?: AbortSignal) {
    if (busy.value) return;
    busy.value = true;
    error.value = "";
    try {
      const account = await api.preference<T>(key, signal);
      if (legacy === null) {
        apply(account);
        return;
      }

      const imported =
        account.value === null ? legacy : merge(account.value, legacy);
      if (imported === null) {
        apply(account);
        conflict.value = true;
        return;
      }
      apply(
        imported === account.value
          ? account
          : await api.savePreference(key, account.version, imported, signal),
      );
      markImported();
    } catch (reason) {
      failed(reason);
    } finally {
      busy.value = false;
    }
  }

  async function write(next: T) {
    if (busy.value || version.value === undefined || error.value) return false;
    busy.value = true;
    try {
      apply(await api.savePreference(key, version.value, next));
      return true;
    } catch (reason) {
      failed(reason);
      return false;
    } finally {
      busy.value = false;
    }
  }

  async function save(next: T) {
    return ready.value ? write(next) : false;
  }

  async function resolve(useBrowser: boolean) {
    if (busy.value || error.value || !conflict.value || legacy === null) return;
    if (!useBrowser) {
      markImported();
      return;
    }
    try {
      localStorage.setItem(
        `${legacyKey}.account-before-import-v1`,
        JSON.stringify(value.value),
      );
    } catch {
      error.value = "이전 계정 설정을 브라우저에 보관할 수 없습니다.";
      return;
    }
    if (await write(legacy)) markImported();
  }

  function refreshOnFocus() {
    void refresh();
  }
  onMounted(() => {
    if (loadOnMount) void refresh();
    window.addEventListener("focus", refreshOnFocus);
  });
  onBeforeUnmount(() => window.removeEventListener("focus", refreshOnFocus));
  return { value, busy, ready, conflict, error, refresh, save, resolve };
}

export function mergeCollapsedGroups(account: string[], browser: string[]) {
  const combined = [...new Set([...account, ...browser])];
  return combined.length === account.length ? account : combined;
}
