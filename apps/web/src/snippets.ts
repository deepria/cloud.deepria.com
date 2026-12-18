export type Snippet = { id: string; name: string; text: string };
export const defaultSnippets: Snippet[] = [
  { id: "heading", name: "제목", text: "## 제목\n" },
  { id: "check", name: "체크리스트", text: "- [ ] 할 일\n" },
  { id: "code", name: "코드 블록", text: "```\n코드\n```\n" },
  { id: "quote", name: "인용", text: "> 기억할 내용\n" },
];
export function snippetKey(user: string) {
  return "cloud.memo-snippets." + user;
}
export function readSnippets(user: string): Snippet[] {
  try {
    const raw = localStorage.getItem(snippetKey(user));
    if (!raw) return structuredClone(defaultSnippets);
    const data = JSON.parse(raw);
    if (!Array.isArray(data) || data.length > 100) throw Error();
    return data.filter(
      (s): s is Snippet =>
        s &&
        typeof s.id === "string" &&
        typeof s.name === "string" &&
        typeof s.text === "string" &&
        s.name.length <= 80 &&
        s.text.length <= 10000,
    );
  } catch {
    return structuredClone(defaultSnippets);
  }
}
export function saveSnippets(user: string, items: Snippet[]) {
  try {
    localStorage.setItem(snippetKey(user), JSON.stringify(items));
    return true;
  } catch {
    return false;
  }
}
