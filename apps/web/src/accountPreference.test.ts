// @vitest-environment jsdom
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import { defineComponent } from "vue";
import { api, type Preference, type PreferenceKey } from "./api";
import {
  mergeCollapsedGroups,
  readLegacy,
  useAccountPreference,
} from "./accountPreference";
import { mergeSnippets } from "./snippets";
import { mergeTabGroups } from "./taskTabGroups";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

it("imports a browser value after a failed write, preserves its source, and never imports it twice", async () => {
  const key = "cloud.tasks.collapsed-groups.alice";
  localStorage.setItem(key, '["none"]');
  let account: Preference<string[]> = { version: 0, value: null };
  vi.spyOn(api, "preference").mockImplementation(
    async <T>() => account as Preference<T>,
  );
  const save = vi
    .spyOn(api, "savePreference")
    .mockRejectedValueOnce(new Error("offline"))
    .mockImplementation(
      async <T>(_key: PreferenceKey, version: number, value: T) => {
        expect(version).toBe(account.version);
        account = { version: version + 1, value: value as string[] };
        return account as Preference<T>;
      },
    );
  const harness = defineComponent({
    setup: () =>
      useAccountPreference<string[]>({
        key: "task-collapsed-groups",
        legacyKey: key,
        legacy: readLegacy(key, (raw) => JSON.parse(raw) as string[]),
        initial: [],
        merge: mergeCollapsedGroups,
      }),
    template: "<button @click='refresh'>Retry</button><span>{{ value }}</span>",
  });
  const first = mount(harness);
  await flushPromises();
  expect(localStorage.getItem(`${key}.imported-v1`)).toBeNull();
  expect(localStorage.getItem(key)).toBe('["none"]');
  await first.get("button").trigger("click");
  await flushPromises();
  expect(account.value).toEqual(["none"]);
  expect(localStorage.getItem(key)).toBe('["none"]');
  first.unmount();

  account = { version: 2, value: [] };
  const nextDeviceUpdate = mount(harness);
  await flushPromises();
  expect(nextDeviceUpdate.get("span").text()).toBe("[]");
  expect(save).toHaveBeenCalledTimes(2);
  nextDeviceUpdate.unmount();
});

it("keeps distinct template edits and requires a choice for incompatible tab membership", () => {
  const server = [{ id: "same-id", name: "회의", text: "서버 수정" }];
  const local = [{ id: "same-id", name: "회의", text: "브라우저 수정" }];
  const merged = mergeSnippets(server, local)!;
  expect(merged.map((item) => item.text)).toEqual([
    "서버 수정",
    "브라우저 수정",
  ]);
  expect(merged[0]?.id).not.toBe(merged[1]?.id);
  expect(mergeSnippets(merged, local)).toBe(merged);

  const tab = { id: "a", name: "업무", tabs: ["category"], collapsed: false };
  expect(mergeTabGroups([tab], [{ ...tab, id: "b", name: "개인" }])).toBeNull();
  expect(
    mergeTabGroups([tab], [{ ...tab, collapsed: true }])?.[0]?.collapsed,
  ).toBe(true);
});
