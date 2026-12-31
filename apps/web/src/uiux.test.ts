// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from "vitest";
import { mount, flushPromises } from "@vue/test-utils";
import { createRouter, createMemoryHistory, RouterView } from "vue-router";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import App from "./App.vue";
import MemoWorkspace from "./MemoWorkspace.vue";
import TaskWorkspaceView from "./TaskWorkspace.vue";
import MarkdownEditor from "./MarkdownEditor.vue";
import FileExplorer from "./FileExplorer.vue";
import FileWorkspace from "./FileWorkspace.vue";
import TransferPanel from "./TransferPanel.vue";
import * as uploadHelpers from "./fileUploads";
import {
  api,
  ApiError,
  type CloudFile,
  type FolderCommand,
  type FolderSnapshot,
  type Preference,
  type StorageUsage,
} from "./api";
import { draftKey, writeDraft } from "./drafts";

const file = (
  id: string,
  name: string,
  folder: string | null = null,
): CloudFile => ({
  id,
  original_name: name,
  folder_id: folder,
  upload_id: id,
  size_bytes: 12,
  status: "ready",
  delete_error: false,
  created_at: "2026-12-18T00:00:00Z",
});
beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});
describe("Markdown source editing", () => {
  it("keeps every source line visible when a selection crosses Markdown syntax", () => {
    const lines = [
      "# 제목",
      "- [ ] 할 일",
      "**강조**와 [링크](https://example.com)",
      "<script>alert(1)</script>",
    ];
    const source = lines.join("\n");
    const wrapper = mount(MarkdownEditor, { props: { modelValue: source } });
    const view = EditorView.findFromDOM(
      wrapper.get(".cm-editor").element as HTMLElement,
    )!;

    const visibleLines = () =>
      wrapper.findAll(".cm-line").map((line) => line.text());
    expect(visibleLines()).toEqual(lines);
    view.dispatch({
      selection: {
        anchor: source.indexOf("할 일"),
        head: source.indexOf("example"),
      },
    });
    expect(visibleLines()).toEqual(lines);
    expect(view.state.doc.toString()).toBe(source);
    expect(wrapper.find("script").exists()).toBe(false);
    wrapper.unmount();
  });
  it("inserts a multi-line snippet at the retained selection as one undo operation", () => {
    const wrapper = mount(MarkdownEditor, {
      props: { modelValue: "before after" },
    });
    const view = EditorView.findFromDOM(
      wrapper.find(".cm-editor").element as HTMLElement,
    )!;
    view.dispatch({ selection: { anchor: 7, head: 12 } });
    wrapper.vm.insert("## 제목\n- [ ] 할 일");
    expect(view.state.doc.toString()).toBe("before ## 제목\n- [ ] 할 일");
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe("before after");
    wrapper.unmount();
  });
});
describe("two explorer interaction", () => {
  it("loads the root and folder metadata together without waiting for usage", async () => {
    let completeFolders!: (snapshot: FolderSnapshot) => void;
    let completeUsage!: (usage: StorageUsage) => void;
    vi.spyOn(api, "folders").mockReturnValue(
      new Promise((resolve) => (completeFolders = resolve)),
    );
    const files = vi.spyOn(api, "files").mockResolvedValue({
      items: [file("one", "a.txt")],
      next_cursor: null,
    });
    const usage = vi.spyOn(api, "storageUsage").mockReturnValue(
      new Promise((resolve) => (completeUsage = resolve)),
    );
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/files", component: FileWorkspace }],
    });
    await router.push("/files");
    const wrapper = mount(FileWorkspace, {
      props: { user: { id: "alice", display_name: "Alice", is_admin: false } },
      global: { plugins: [router], stubs: { TransferPanel: true } },
    });
    await flushPromises();
    expect(files).toHaveBeenCalledExactlyOnceWith(null, null);
    expect(usage).toHaveBeenCalledTimes(1);
    expect(wrapper.find(".dual-file-row").exists()).toBe(false);
    expect(wrapper.find(".files-empty").exists()).toBe(false);

    completeFolders({
      version: 1,
      items: [{ id: "folder", name: "자료", parent_id: null }],
    });
    await flushPromises();
    expect(wrapper.get(".folder-list-row").text()).toContain("자료");
    expect(wrapper.get(".dual-file-row").text()).toContain("a.txt");
    expect(wrapper.get(".file-capacity").text()).toBe("");
    completeUsage({
      storage_limit_bytes: null,
      used_bytes: 12,
      reserved_bytes: 12,
      file_count: 1,
    });
    await flushPromises();
    expect(wrapper.get(".file-capacity").text()).toContain("12 B");
    expect(files).toHaveBeenCalledTimes(1);
    wrapper.unmount();
  });
  it("opens the tree independently, emits multi-selection, and sorts only its pane", async () => {
    const wrapper = mount(FileExplorer, {
      props: {
        label: "A 경로",
        moveMode: true,
        folder: null,
        sort: "newest",
        files: [file("one", "a.txt"), file("two", "b.txt")],
        folders: [],
        selected: ["one"],
        loading: false,
        error: "",
        more: false,
        busy: false,
      },
    });
    const list = wrapper.find(".pane-file-list").element;
    await wrapper.find('[aria-label="폴더 트리"]').trigger("click");
    expect(wrapper.find(".file-tree-overlay").exists()).toBe(true);
    expect(wrapper.find(".pane-file-list").element).toBe(list);
    await wrapper.find('[aria-label="b.txt 선택"]').setValue(true);
    expect(wrapper.emitted("select")?.at(-1)).toEqual([["one", "two"]]);
    await wrapper.find('[aria-label="파일 정렬"]').trigger("click");
    await wrapper.findAll(".sort-popover button")[2]!.trigger("click");
    expect(wrapper.emitted("sort")).toEqual([["name_asc"]]);
    wrapper.unmount();
  });
  it("keeps download but disables drag gestures and drop highlights in basic mode", async () => {
    const wrapper = mount(FileExplorer, {
      props: {
        moveMode: false,
        label: "A 경로",
        folder: null,
        sort: "newest",
        files: [file("one", "a.txt")],
        folders: [],
        selected: ["one"],
        loading: false,
        error: "",
        more: false,
        busy: false,
      },
    });
    const row = wrapper.get(".dual-file-row"),
      list = wrapper.get(".pane-file-list");
    await row.trigger("dragstart");
    await list.trigger("dragover");
    expect(list.classes()).not.toContain("drop-active");
    await list.trigger("drop");
    expect(wrapper.emitted("drag")).toBeUndefined();
    expect(wrapper.emitted("drop")).toBeUndefined();
    expect(wrapper.find(".move-selection").exists()).toBe(false);
    await wrapper.get('[aria-label="선택 다운로드"]').trigger("click");
    expect(wrapper.emitted("download")).toHaveLength(1);
    await wrapper.setProps({ moveMode: true });
    await row.trigger("dragstart");
    await list.trigger("dragover");
    expect(list.classes()).toContain("drop-active");
    await list.trigger("drop");
    expect(wrapper.emitted("drag")).toHaveLength(1);
    expect(wrapper.emitted("drop")).toHaveLength(1);
    wrapper.unmount();
  });
  it("retries an ambiguous batch item with the same command instead of submitting duplicate moves", async () => {
    const files = [
      file("one", "a.txt", "source"),
      file("two", "b.txt", "source"),
    ];
    const metadata = {
      version: 1,
      items: [
        { id: "source", parent_id: null, name: "원본" },
        { id: "target", parent_id: null, name: "대상" },
      ],
    };
    vi.spyOn(api, "folders").mockImplementation(async () =>
      structuredClone(metadata),
    );
    vi.spyOn(api, "files").mockImplementation(async (_cursor, folder) => ({
      items: structuredClone(files.filter((f) => f.folder_id === folder)),
      next_cursor: null,
    }));
    vi.spyOn(api, "storageUsage").mockResolvedValue({
      storage_limit_bytes: null,
      used_bytes: 24,
      reserved_bytes: 24,
      file_count: 2,
    });
    const sent: FolderCommand[] = [];
    vi.spyOn(api, "folderAction").mockImplementation(async (command) => {
      sent.push(structuredClone(command));
      if (sent.length === 2) throw new ApiError(0, "응답 유실");
      const action = command.action;
      if (action.type === "move_file")
        files.find((f) => f.id === action.id)!.folder_id = action.folder_id;
      metadata.version++;
      return structuredClone(metadata);
    });
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/files", component: { template: "<div />" } }],
    });
    await router.push("/files");
    await router.isReady();
    const wrapper = mount(FileWorkspace, {
      props: { user: { id: "alice", display_name: "Alice", is_admin: false } },
      global: { plugins: [router], stubs: { TransferPanel: true } },
    });
    await flushPromises();
    expect(wrapper.findAllComponents(FileExplorer)).toHaveLength(1);
    expect(api.files).toHaveBeenCalledTimes(1);
    await wrapper.get('[aria-label="이동 모드"]').trigger("click");
    await flushPromises();
    let panes = wrapper.findAllComponents(FileExplorer);
    panes[0]!.vm.$emit("navigate", "source");
    panes[1]!.vm.$emit("navigate", "target");
    await flushPromises();
    panes = wrapper.findAllComponents(FileExplorer);
    panes[0]!.vm.$emit("select", ["one", "two"]);
    await flushPromises();
    await wrapper.get('[aria-label="기본 모드"]').trigger("click");
    await flushPromises();
    expect(wrapper.findAllComponents(FileExplorer)).toHaveLength(1);
    expect(wrapper.find(".move-selection").exists()).toBe(false);
    expect(wrapper.get(".dual-file-row").attributes("draggable")).toBe("false");
    expect(wrapper.getComponent(FileExplorer).props("selected")).toEqual([
      "one",
      "two",
    ]);
    panes[0]!.vm.$emit("move");
    await flushPromises();
    expect(sent).toHaveLength(0);
    await wrapper.get('[aria-label="이동 모드"]').trigger("click");
    await flushPromises();
    expect(wrapper.findAllComponents(FileExplorer)[1]!.props("folder")).toBe(
      "target",
    );
    expect(wrapper.get(".dual-file-row").attributes("draggable")).toBe("true");
    panes[0]!.vm.$emit("move");
    await flushPromises();
    expect(sent).toHaveLength(2);
    expect(
      wrapper.get('[aria-label="기본 모드"]').attributes("disabled"),
    ).toBeDefined();
    expect(wrapper.text()).toContain("1개 이동 완료");
    const retry = wrapper
      .findAll("button")
      .find((b) => b.text().includes("결과 확인 후 이동 계속"))!;
    await retry.trigger("click");
    await flushPromises();
    expect(sent).toHaveLength(3);
    expect(sent[2]).toEqual(sent[1]);
    expect(files.every((f) => f.folder_id === "target")).toBe(true);
    expect(wrapper.text()).not.toContain("결과 확인 후 이동 계속");
    wrapper.unmount();
  });
});

describe("upload resume location", () => {
  it("shows the original reservation folder when resuming from a different pane", async () => {
    const hash = "a".repeat(64);
    uploadHelpers.saveUpload("alice", {
      key: "00000000-0000-4000-8000-000000000004",
      fingerprint: hash,
      name: "resume.txt",
      size: 3,
      folderId: "00000000-0000-4000-8000-000000000006",
      fileId: "00000000-0000-4000-8000-000000000005",
    });
    vi.spyOn(uploadHelpers, "fingerprint").mockResolvedValue(hash);
    const send = vi
      .spyOn(uploadHelpers, "sendUpload")
      .mockResolvedValue("00000000-0000-4000-8000-000000000005");
    vi.spyOn(api, "folders").mockResolvedValue({
      version: 1,
      items: [
        {
          id: "00000000-0000-4000-8000-000000000006",
          parent_id: null,
          name: "원래 폴더",
        },
      ],
    });
    vi.spyOn(api, "file").mockResolvedValue(
      file(
        "00000000-0000-4000-8000-000000000005",
        "resume.txt",
        "00000000-0000-4000-8000-000000000006",
      ),
    );
    const wrapper = mount(TransferPanel, { props: { userId: "alice" } });
    wrapper.vm.select("00000000-0000-4000-8000-000000000007", "새 폴더");
    const input = wrapper.find("input[type=file]");
    Object.defineProperty(input.element, "files", {
      value: [new File(["abc"], "resume.txt")],
      configurable: true,
    });
    await input.trigger("change");
    await flushPromises();
    await wrapper
      .findAll("button")
      .find((b) => b.text() === "업로드 시작")!
      .trigger("click");
    await flushPromises();
    expect(send).toHaveBeenCalledOnce();
    expect(send.mock.calls[0]![2].folderId).toBe(
      "00000000-0000-4000-8000-000000000006",
    );
    expect(wrapper.text()).toContain("원래 폴더");
    expect(wrapper.text()).not.toContain("새 폴더");
    wrapper.unmount();
  });
});

describe("workspace guidance", () => {
  const props = {
    user: { id: "alice", display_name: "Alice", is_admin: false },
  };
  it.each([true, false])(
    "shows the dock for admin=%s and keeps memo details selected",
    async (is_admin) => {
      vi.spyOn(api, "me").mockResolvedValue({ ...props.user, is_admin });
      const router = createRouter({
        history: createMemoryHistory(),
        routes: [
          {
            name: "memos",
            path: "/memos/:id?",
            component: { template: "<div/>" },
          },
        ],
      });
      await router.push("/memos/123");
      const wrapper = mount(App, { global: { plugins: [router] } });
      await flushPromises();
      expect(wrapper.findAll(".app-navigation a").map((a) => a.text())).toEqual(
        is_admin
          ? ["메모", "할 일", "파일", "관리"]
          : ["메모", "할 일", "파일"],
      );
      expect(wrapper.get(".app-navigation [aria-current=page]").text()).toBe(
        "메모",
      );
      wrapper.unmount();
    },
  );
  it("retains a draft across search and focus changes", async () => {
    vi.spyOn(api, "list").mockResolvedValue({
      items: ["회의", "여행"].map((title, i) => ({
        title,
        id: String(i),
        version: 1,
        updated_at: "2026-12-19T00:00:00Z",
      })),
      next_cursor: null,
    });
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/memos/:id?", component: MemoWorkspace }],
    });
    await router.push("/memos/new");
    const wrapper = mount(MemoWorkspace, {
      props,
      global: { plugins: [router], stubs: { MarkdownEditor: true } },
    });
    await flushPromises();
    await wrapper.get("#memo-title").setValue("작성 중");
    await wrapper.get(".memo-search").setValue("회의");
    expect(wrapper.findAll(".memo-list li")).toHaveLength(1);
    await wrapper.get('[aria-label="집중 모드"]').trigger("click");
    expect(wrapper.find(".memo-list").exists()).toBe(false);
    await wrapper.get('[aria-label="목록 보기"]').trigger("click");
    expect((wrapper.get("#memo-title").element as HTMLInputElement).value).toBe(
      "작성 중",
    );
    expect(wrapper.findAll(".memo-list li")).toHaveLength(1);
    wrapper.unmount();
  });
  it("opens a new memo directly in the editor and prompts for completion", async () => {
    vi.spyOn(api, "list").mockResolvedValue({ items: [], next_cursor: null });
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/memos/:id?", component: MemoWorkspace }],
    });
    await router.push("/memos/new");
    const wrapper = mount(MemoWorkspace, {
      props,
      global: { plugins: [router], stubs: { MarkdownEditor: true } },
    });
    await flushPromises();
    await wrapper.get("#memo-title").setValue("새 제목");
    expect(wrapper.text()).toContain("처음에는 완료를 눌러 메모를 저장하세요");
    expect(wrapper.text()).not.toContain("저장 대기");
    wrapper.unmount();
  });
  it("opens saved Markdown, recovers a draft on request, and stays in edit mode after a failed completion", async () => {
    const body =
      "## 섹션\n\n- [x] 점검\n\n<script>alert(1)</script>\n\n[위험한 링크](javascript:alert%281%29)";
    const memo = {
      id: "memo",
      title: "서버 제목",
      body,
      version: 1,
      created_at: "2026-12-19T00:00:00Z",
      updated_at: "2026-12-19T00:00:00Z",
    };
    vi.spyOn(api, "list").mockResolvedValue({
      items: [memo],
      next_cursor: null,
    });
    vi.spyOn(api, "read").mockResolvedValue(memo);
    const update = vi
      .spyOn(api, "update")
      .mockRejectedValueOnce(new ApiError(503, "저장 실패"))
      .mockResolvedValueOnce({ ...memo, title: "복구한 초안", version: 2 });
    writeDraft(draftKey(props.user.id, memo.id), {
      title: "복구한 초안",
      body,
      version: memo.version,
      requestKey: null,
    });
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/memos/:id?", component: MemoWorkspace, props }],
    });
    await router.push("/memos/memo");
    const wrapper = mount(RouterView, { global: { plugins: [router] } });
    await flushPromises();
    expect(wrapper.get(".memo-reader h1").text()).toBe("서버 제목");
    expect(wrapper.get(".memo-prose h2").text()).toBe("섹션");
    expect(
      wrapper.get(".memo-prose input:checked").attributes(),
    ).toHaveProperty("disabled");
    expect(wrapper.find(".memo-prose script, .memo-prose a").exists()).toBe(
      false,
    );
    expect(wrapper.find("#memo-title").exists()).toBe(false);
    const newMemo = wrapper.get('.memo-chrome a[aria-label="새 메모"]');
    const continueDraft = wrapper.get(
      '.memo-chrome button[aria-label="초안 이어쓰기"]',
    );
    expect(newMemo.get("svg").classes()).toContain("lucide-plus");
    expect(continueDraft.get("svg").classes()).toContain("lucide-pencil");
    await continueDraft.trigger("click");
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    const deleteMemo = vi.spyOn(api, "delete").mockResolvedValue(undefined);
    const trash = wrapper.get('.memo-chrome button[aria-label="메모 삭제"]');
    expect(trash.get("svg").classes()).toContain("lucide-trash-2");
    expect(
      wrapper.find('#memo-form button[aria-label="메모 삭제"]').exists(),
    ).toBe(false);
    await trash.trigger("click");
    expect(confirm).toHaveBeenCalledWith(
      "이 메모를 삭제할까요? 작성 중인 초안도 함께 사라집니다.",
    );
    expect(deleteMemo).not.toHaveBeenCalled();
    const done = wrapper.get('.memo-chrome button[aria-label="완료"]');
    expect(done.attributes("form")).toBe("memo-form");
    expect(done.get("svg").classes()).toContain("lucide-check");
    expect(
      wrapper.find('.memo-chrome button[aria-label="문법 도구"]').exists(),
    ).toBe(true);
    expect((wrapper.get("#memo-title").element as HTMLInputElement).value).toBe(
      "복구한 초안",
    );
    expect(update).not.toHaveBeenCalled();

    await wrapper.get("#memo-form").trigger("submit");
    await flushPromises();
    expect(wrapper.get(".memo-save-status[role=status]").text()).toBe(
      "저장 실패",
    );
    expect(wrapper.find("#memo-title").exists()).toBe(true);

    await wrapper.get("#memo-form").trigger("submit");
    await flushPromises();
    expect(update).toHaveBeenLastCalledWith(
      "memo",
      { title: "복구한 초안", body },
      1,
    );
    expect(wrapper.get(".memo-reader h1").text()).toBe("복구한 초안");
    expect(
      wrapper.find('.memo-chrome button[aria-label="편집"]').exists(),
    ).toBe(true);
    expect(localStorage.getItem(draftKey(props.user.id, memo.id))).toBeNull();
    expect(router.currentRoute.value.path).toBe("/memos/memo");
    wrapper.unmount();
  });
  it("distinguishes an empty board from a completed-only view", async () => {
    vi.spyOn(api, "tasks").mockResolvedValue({
      version: 1,
      tasks: [],
      groups: [],
    });
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/tasks", component: TaskWorkspaceView }],
    });
    await router.push("/tasks");
    const wrapper = mount(TaskWorkspaceView, {
      props,
      global: { plugins: [router] },
    });
    await flushPromises();
    expect(wrapper.text()).toContain("첫 할 일");
    await wrapper.get("select").setValue("done");
    expect(wrapper.text()).toContain("완료한 할 일이 없습니다");
    expect(wrapper.text()).not.toContain("첫 할 일");
    wrapper.unmount();
  });
  it("renders the first task board with its grouping and folding preferences", async () => {
    const now = "2026-12-21T00:00:00Z";
    const tasks = vi.spyOn(api, "tasks").mockResolvedValue({
      version: 1,
      tasks: [{
        id: "task",
        group_id: "group",
        title: "할 일",
        notes: "",
        priority: 0,
        completed: false,
        position: 0,
        created_at: now,
        updated_at: now,
        due_date: null,
        action_url: null,
        action_label: null,
        source_url: null,
      }],
      groups: [{ id: "group", name: "분류", position: 0 }],
    });
    let completeTabs!: () => void;
    const preferences = vi.spyOn(api, "preference").mockImplementation(
      async <T>(key: Parameters<typeof api.preference>[0]) => {
        if (key === "task-collapsed-groups")
          return { version: 1, value: ["group"] } as Preference<T>;
        await new Promise<void>((resolve) => (completeTabs = resolve));
        return {
          version: 1,
          value: [{ id: "tabs", name: "묶음", tabs: ["group"], collapsed: true }],
        } as Preference<T>;
      },
    );
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: "/tasks", component: TaskWorkspaceView }],
    });
    await router.push("/tasks");
    const wrapper = mount(TaskWorkspaceView, {
      props,
      global: { plugins: [router] },
    });
    await flushPromises();
    expect(tasks).toHaveBeenCalledTimes(1);
    expect(preferences.mock.calls.map(([key]) => key)).toEqual([
      "task-collapsed-groups",
      "task-tab-groups",
    ]);
    expect(wrapper.find(".task-quick-add").exists()).toBe(false);

    completeTabs();
    await flushPromises();
    expect(wrapper.get(".task-category-tab-toggle").text()).toContain("묶음");
    expect(wrapper.get(".task-group-toggle").attributes("aria-expanded")).toBe(
      "false",
    );
    wrapper.unmount();
  });
});
