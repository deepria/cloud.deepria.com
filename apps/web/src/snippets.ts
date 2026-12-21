import { readLegacy, useAccountPreference } from "./accountPreference";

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
export function parseSnippets(raw: string): Snippet[] | null {
  const data: unknown = JSON.parse(raw);
  if (!Array.isArray(data) || data.length > 100) return null;
  return data.filter(
    (s): s is Snippet =>
      s &&
      typeof s.id === "string" &&
      typeof s.name === "string" &&
      typeof s.text === "string" &&
      s.name.length <= 80 &&
      s.text.length <= 10000,
  );
}

export function useSnippetPreference(userId: string) {
  const legacyKey = snippetKey(userId);
  return useAccountPreference({
    key: "memo-snippets",
    legacyKey,
    legacy: readLegacy(legacyKey, parseSnippets),
    initial: defaultSnippets,
    merge: mergeSnippets,
  });
}

export function mergeSnippets(account: Snippet[], browser: Snippet[]) {
  const contents = new Set(
    account.map((item) => JSON.stringify([item.name, item.text])),
  );
  const ids = new Set(account.map((item) => item.id));
  const imported: Snippet[] = [];
  for (const item of browser) {
    const content = JSON.stringify([item.name, item.text]);
    if (contents.has(content)) continue;
    const id = ids.has(item.id) ? crypto.randomUUID() : item.id;
    imported.push({ ...item, id });
    contents.add(content);
    ids.add(id);
  }
  if (account.length + imported.length > 500) return null;
  return imported.length ? [...account, ...imported] : account;
}

export const snippetExamples: { name: string; items: Omit<Snippet, "id">[] }[] =
  [
    {
      name: "제목과 텍스트",
      items: [
        { name: "제목 단계", text: "# 큰 제목\n\n## 섹션\n\n### 세부 항목\n" },
        { name: "굵게", text: "**중요한 내용**" },
        { name: "기울임", text: "*강조할 내용*" },
        { name: "굵게 + 기울임", text: "***특히 중요한 내용***" },
        { name: "취소선", text: "~~이전 계획~~ 새 계획" },
        {
          name: "문단 나누기",
          text: "첫 문단입니다.\n\n두 번째 문단입니다.\n",
        },
        { name: "구분선", text: "\n\n---\n\n" },
        { name: "기호 그대로 쓰기", text: "\\*별표\\*와 \\# 해시 기호" },
      ],
    },
    {
      name: "목록과 체크리스트",
      items: [
        { name: "글머리 목록", text: "- 첫 항목\n- 둘째 항목\n" },
        { name: "번호 목록", text: "1. 준비\n2. 실행\n3. 확인\n" },
        {
          name: "중첩 목록",
          text: "- 상위 항목\n  - 하위 항목\n  - 다른 하위 항목\n",
        },
        {
          name: "할 일과 완료한 일",
          text: "- [ ] 해야 할 일\n- [x] 끝낸 일\n",
        },
        {
          name: "중첩 체크리스트",
          text: "- [ ] 자료 준비\n  - [x] 초안 작성\n  - [ ] 초안 검토\n",
        },
      ],
    },
    {
      name: "링크, 인용, 코드와 표",
      items: [
        { name: "링크", text: "[참고 문서](https://example.com)" },
        {
          name: "참조 링크",
          text: "[자료 보기][ref]\n\n[ref]: https://example.com\n",
        },
        {
          name: "이미지와 대체 텍스트",
          text: "![이미지 설명](https://example.com/image.png)",
        },
        { name: "자동 링크", text: "<https://example.com>" },
        { name: "인용문", text: "> 인용할 문장\n>\n> 두 번째 문단\n" },
        { name: "중첩 인용", text: "> 원문\n>\n>> 원문에서 인용한 문장\n" },
        { name: "인라인 코드", text: "`npm run build`" },
        {
          name: "언어를 지정한 코드 블록",
          text: "```js\nconst name = '메모';\nconsole.log(name);\n```\n",
        },
        {
          name: "정렬이 있는 표",
          text: "| 항목 | 상태 | 수량 |\n| :--- | :---: | ---: |\n| 자료 | 준비 중 | 3 |\n| 초안 | 완료 | 1 |\n",
        },
      ],
    },
    {
      name: "바로 쓰는 메모 서식",
      items: [
        {
          name: "회의록",
          text: "## 회의 개요\n- 날짜:\n- 참석자:\n\n## 논의\n- \n\n## 결정 사항\n- \n\n## 후속 작업\n- [ ] 할 일 · 담당 · 기한\n",
        },
        {
          name: "하루 계획",
          text: "## 오늘의 목표\n- [ ] 가장 중요한 일\n\n## 일정\n| 시간 | 일정 |\n| --- | --- |\n| 09:00 | 업무 시작 |\n\n## 회고\n- 잘된 점:\n- 내일 할 일:\n",
        },
        {
          name: "주간 보고",
          text: "## 이번 주에 완료한 일\n- [x] \n\n## 진행 중인 일\n- [ ] \n\n## 지원이 필요한 일\n- \n\n## 다음 주 계획\n1. \n",
        },
        {
          name: "프로젝트 계획",
          text: "## 목표\n- \n\n## 일정\n| 단계 | 담당 | 기한 |\n| --- | --- | --- |\n| 기획 |  |  |\n\n## 다음 작업\n- [ ] \n",
        },
        {
          name: "의사결정 기록",
          text: "## 배경\n- \n\n## 선택지\n1. \n2. \n\n## 결정과 이유\n> \n\n## 다시 검토할 조건\n- \n",
        },
        {
          name: "독서·학습 메모",
          text: "## 자료\n[제목](https://example.com)\n\n## 핵심 내용\n- \n\n## 기억할 문장\n> \n\n## 더 알아볼 것\n- [ ] \n",
        },
      ],
    },
  ];
