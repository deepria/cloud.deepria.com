export type TabGroup = {
  id: string;
  name: string;
  tabs: string[];
  collapsed: boolean;
};

export function parseTabGroups(raw: string): TabGroup[] | null {
  const value: unknown = JSON.parse(raw);
  if (!Array.isArray(value)) return null;
  return value.filter(
    (group): group is TabGroup =>
      group &&
      typeof group.id === "string" &&
      typeof group.name === "string" &&
      typeof group.collapsed === "boolean" &&
      Array.isArray(group.tabs) &&
      group.tabs.every((tab: unknown) => typeof tab === "string"),
  );
}

export function mergeTabGroups(account: TabGroup[], browser: TabGroup[]) {
  const result = [...account];
  let changed = false;
  for (const legacy of browser) {
    const same = result.findIndex(
      (group) =>
        group.name === legacy.name &&
        group.tabs.length === legacy.tabs.length &&
        group.tabs.every((id) => legacy.tabs.includes(id)),
    );
    if (same >= 0) {
      const group = result[same]!;
      if (legacy.collapsed && !group.collapsed) {
        result[same] = { ...group, collapsed: true };
        changed = true;
      }
    } else {
      if (
        result.some(
          (group) =>
            group.id === legacy.id ||
            group.tabs.some((id) => legacy.tabs.includes(id)),
        )
      )
        return null;
      result.push(legacy);
      changed = true;
    }
  }
  if (
    result.length > 100 ||
    result.reduce((total, group) => total + group.tabs.length, 0) > 100
  )
    return null;
  return changed ? result : account;
}
