// @vitest-environment jsdom
import { flushPromises, mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";
import TaskCategoryTabs from "./TaskCategoryTabs.vue";
import { useAccountPreference } from "./accountPreference";
import { api, type Preference, type PreferenceKey } from "./api";
import { mergeTabGroups, type TabGroup } from "./taskTabGroups";

it("groups category tabs, remembers folding, and leaves All and Unclassified accessible", async () => {
  localStorage.clear();
  let server: Preference<TabGroup[]> = { version: 0, value: null };
  vi.spyOn(api, "preference").mockImplementation(
    async <T>() => server as Preference<T>,
  );
  vi.spyOn(api, "savePreference").mockImplementation(
    async <T>(_key: PreferenceKey, version: number, value: T) => {
      expect(version).toBe(server.version);
      server = { version: version + 1, value: value as TabGroup[] };
      return server as Preference<T>;
    },
  );
  const workspace = defineComponent({
    setup() {
      const preferences = useAccountPreference<TabGroup[]>({
        key: "task-tab-groups",
        legacyKey: "cloud.tasks.category-tab-groups.alice",
        legacy: null,
        initial: [],
        merge: mergeTabGroups,
      });
      return () =>
        h(TaskCategoryTabs, {
          preferences,
          categories: [
            { id: "a", name: "첫 분류" },
            { id: "b", name: "둘째 분류" },
            { id: "c", name: "다른 분류" },
          ],
          selected: "a",
        });
    },
  });
  const options = {
    global: {
      stubs: { OverlayPanel: { template: "<div><slot /></div>" } },
    },
  };
  const wrapper = mount(workspace, options);
  await flushPromises();
  await wrapper.get('[aria-label="탭 그룹 만들기"]').trigger("click");
  expect(wrapper.findAll("fieldset input")).toHaveLength(3);
  await wrapper.get("#task-tab-group-name").setValue("내 탭 그룹");
  await wrapper.get('fieldset input[value="a"]').setValue(true);
  await wrapper.get('fieldset input[value="b"]').setValue(true);
  await wrapper.get("form").trigger("submit");
  await flushPromises();
  expect(wrapper.get(".task-category-tab-members").text()).toBe(
    "첫 분류둘째 분류",
  );
  await wrapper.get(".task-category-tab-toggle").trigger("click");
  await flushPromises();
  expect(
    wrapper.get(".task-category-tab-toggle").attributes("aria-expanded"),
  ).toBe("false");
  wrapper.unmount();

  localStorage.clear();
  const restored = mount(workspace, options);
  await flushPromises();
  const toggle = restored.get(".task-category-tab-toggle");
  const members = restored.get<HTMLElement>(
    ".task-category-tab-members",
  ).element;
  expect(toggle.attributes("aria-expanded")).toBe("false");
  expect(members.style.display).toBe("none");
  expect(
    restored
      .findAll("nav > button")
      .slice(0, 2)
      .map((button) => button.text()),
  ).toEqual(["전체", "미분류"]);
  await toggle.trigger("click");
  await flushPromises();
  expect(members.style.display).toBe("");
  await restored
    .findAll(".task-category-tab-members button")[1]!
    .trigger("click");
  expect(restored.getComponent(TaskCategoryTabs).emitted("select")).toEqual([["b"]]);

  await restored.get('[aria-label="내 탭 그룹 탭 그룹 설정"]').trigger("click");
  await restored.get('form button[type="button"]').trigger("click");
  await flushPromises();
  expect(restored.find(".task-category-tab-group").exists()).toBe(false);
  expect(
    restored.findAll("nav > button").map((button) => button.text()),
  ).toContain("둘째 분류");
  restored.unmount();
  vi.restoreAllMocks();
});
