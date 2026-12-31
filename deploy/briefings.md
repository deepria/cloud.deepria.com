# 할 일 브리핑 연동

Deepria Cloud의 `POST /api/integrations/briefings`에 브리핑을 보내면 지정한 계정의 기존 할 일 화면에 저장됩니다. 대상 계정에서 `브리핑` 분류를 한 번 만든 뒤 운영자가 계정과 분류의 UUID를 지정합니다. 게임은 `[젠존제]`, `[니케]`처럼 제목 앞에 표시합니다.

## 요청과 응답

`Content-Type: application/json`과 `Authorization: Bearer <BRIEFING_API_KEY>`를 보냅니다. Cloudflare Access를 적용한 주소에서는 서비스 토큰 헤더 두 개도 필요합니다.

```json
{
  "items": [
    {
      "external_id": "zzz:redeem:WITHCECILIA",
      "game": "젠존제",
      "title": "리딤코드 WITHCECILIA 등록",
      "details": "공식 등록 페이지에서 계정에 로그인한 뒤 코드를 등록하세요.",
      "due_date": "2027-01-31",
      "source_url": "https://zenless.hoyoverse.com/",
      "action_url": "https://zenless.hoyoverse.com/redemption?code=WITHCECILIA",
      "action_label": "젠존제 리딤코드 등록하기"
    }
  ]
}
```

위 코드는 요청 형식 예시입니다. 실제 전송에는 공식 공지에서 확인한 URL과 마감일을 사용합니다. 마감일이 알려지지 않았다면 `due_date`를 생략하거나 `null`로 보냅니다. 마감일은 시간대가 없는 `YYYY-MM-DD` 달력 날짜입니다.

- 한 번에 1~50개, JSON 본문은 최대 256 KiB입니다. 항목 하나라도 잘못되거나 신규 항목을 포함해서 계정의 기존 1,000개 한도를 넘기면 요청 전체가 취소됩니다.
- `external_id`는 계정 내에서 고정합니다. 첫 글자는 ASCII 영문 또는 숫자이며, 이후에는 ASCII 영문, 숫자, 점, 밑줄, 콜론, 하이픈을 사용해 최대 128자로 만듭니다. 코드에는 게임과 코드, 이벤트에는 공식 이벤트 ID와 필요한 경우 회차를 사용합니다. 조사 시각과 제목을 ID에 넣으면 정정 및 재시도 때 ID가 바뀔 수 있습니다.
- 게임명은 40자, 게임 접두사를 포함한 제목은 200자, 상세 내용은 2,000자, 실행 링크 이름은 100자 이내입니다. 두 링크는 각각 2,048바이트 이내의 사용자 정보 없는 절대 HTTPS URL입니다. 주소는 브라우저에서 열리며, 공식 출처인지 확인할 책임은 브리핑 발신자에게 있습니다.
- 외부 요청에 계정, 분류, 완료 상태나 기타 할 일 속성을 넣으면 거부됩니다. 등록 결과에는 생성·건너뜀 수만 들어갑니다.

처음 등록하면 HTTP 200과 `{"created":1,"skipped":0}`, 같은 ID를 재전송하면 HTTP 200과 `{"created":0,"skipped":1}`을 반환합니다. 배치 안에서도 처음 나타난 ID가 우선합니다. 한 번 등록한 ID는 내용이 달라져도 이미 처리된 것으로 봅니다. 사용자가 수정, 이동, 완료, 삭제한 뒤에도 이 규칙을 적용합니다. 생성이 있는 배치는 보드 버전을 한 번 올립니다.

| HTTP | 의미 |
| --- | --- |
| 401 | Axum 서비스 키 누락 또는 불일치 |
| 404 | 연동 비활성화 |
| 405 | POST 이외의 메서드 |
| 409 | 대상 계정 또는 분류를 사용할 수 없음 |
| 413 | 요청 크기 초과 |
| 422 | JSON 또는 입력값 오류, 배치나 보드 항목 수 초과 |
| 503 | DB 등 일시적인 서비스 장애 |

Cloudflare가 자체 오류를 먼저 반환할 수 있습니다. 네트워크 오류나 5xx 뒤에는 같은 JSON으로 재시도합니다. 401/403과 409는 설정을 확인한 뒤, 413/422는 입력이나 보드 용량을 확인한 뒤 재시도합니다. 실패한 트랜잭션의 ID는 다시 보낼 수 있습니다.

기존 할 일 API의 `create_task`와 `edit_task`에도 `due_date`, `action_url`, `action_label`을 보낼 수 있습니다. 수정에서 값을 생략하면 현재 마감일이나 링크를 유지합니다. 마감일을 지우려면 `due_date: null`, 링크를 지우려면 `action_url: null`을 보냅니다. 링크 이름을 변경하려면 URL과 이름을 함께 보냅니다. URL만 보내면 기본 링크 이름으로 표시합니다. 브리핑의 공식 출처는 읽기 응답의 `source_url`에 표시됩니다. 실행 링크를 열면 새 탭에서 사용자가 직접 로그인할 수 있습니다. 완료 여부는 기존 체크박스로 따로 저장합니다.

## Coolify 운영 순서

1. 승인된 릴리스의 API·웹 이미지 digest와 DB 스키마 매니페스트를 확인합니다. 검증된 DB 백업과 복구 계획을 확보하고, [배포 컨트롤러의 DB 계약 변경 절차](cd/README.md)에 따라 승인된 작업 시간에 배포 타이머를 일시 중지합니다. 이 변경에는 수동 DB 전환이 필요합니다.
2. 마이그레이션 역할의 `MIGRATION_DATABASE_URL`을 사용해 승인된 API 이미지에서 `migrate`를 실행합니다. DB 관리자가 `cloud_stage`에 [briefing-grants.sql](briefing-grants.sql)을 적용합니다. 기존 할 일 권한에 더해 `cloud_stage_api`는 `app.briefing_receipts`에 SELECT, INSERT만 갖습니다. 적용된 스키마의 체크섬과 유효 권한을 확인합니다.
3. 기존 Coolify 서비스에 해당 API·웹 이미지 digest를 적용합니다. 처음에는 `BRIEFING_API_KEY`를 비워 둡니다. 공개 `/api/version`, `/api/ready`, 로그인·할 일 화면을 검증한 뒤 설치된 DB 계약과 배포 기준선을 실제 상태에 맞춰 갱신합니다. 이전 이미지는 새 스키마에서 준비 상태 검사를 통과하지 않으므로 장애 복구는 승인된 DB 복구 절차를 함께 사용합니다.
4. 대상 계정으로 로그인해 할 일의 그룹 관리에서 `브리핑`을 생성합니다. 인증된 `GET /api/me`의 `id`와 `GET /api/tasks`의 해당 `groups[].id`를 확인합니다. Coolify 환경변수 `BRIEFING_OWNER_ID`와 `BRIEFING_GROUP_ID`로 각각 설정하고, 기존 Compose의 `api.environment`에 이 변수와 `BRIEFING_API_KEY`를 매핑합니다. 비밀의 실제 값은 Compose에 작성하지 않습니다. Compose 계약이 바뀌면 배포 컨트롤러의 기준선에도 반영합니다. 이름 변경 후에도 같은 UUID로 등록합니다. 분류 삭제 시 기존 처리 ID는 계속 건너뛰고 신규 ID는 409를 반환합니다. 다시 받으려면 새 분류를 만든 뒤 운영자가 UUID를 갱신합니다.
5. 아래 Access 설정과 원본 접근 제한을 확인한 후 전용 비밀 키를 발급합니다. 보안 저장소에서 32바이트 난수의 64자리 16진수 값으로 생성하고 Coolify의 API 런타임 비밀 `BRIEFING_API_KEY`에 주입합니다. DB 마이그레이션과 업로드 검증 컨테이너에는 전달하지 않습니다. 값이 비어 있으면 연동은 404를 반환하며, 값이 설정된 상태에서 키나 UUID 형식이 잘못되면 API 시작이 실패합니다.
6. 승인된 시험 항목을 한 건 전송하고 동일 ID를 재전송합니다. 올바른 인증 조합에서만 등록되는지, 세션으로만 전송하거나 키로 기존 할 일 API를 호출하면 거부되는지 확인합니다. 실행 링크를 열고 완료 체크를 한 후 같은 ID를 다시 보내 완료가 유지되는지 확인합니다. 공개 리비전과 새 배포 기준선까지 확인한 후 타이머를 재개합니다.

비활성화하려면 Dot 발송을 중지하고 API의 `BRIEFING_API_KEY`를 비운 뒤 재시작합니다. 키와 Access 서비스 토큰을 회전할 때는 자동 전송을 잠시 멈추고 발신 측 비밀 설정과 Coolify 런타임을 갱신한 뒤 한 건을 검증합니다. 처리 이력은 이후 재활성화에 사용되므로 보존합니다.

## Cloudflare Access와 Dot

1. Cloudflare Zero Trust에서 `cloud.deepria.com/api/integrations/briefings` 경로 전용 Self-hosted Access 애플리케이션을 추가합니다. 이 애플리케이션에서 전용 서비스 토큰 하나를 포함하는 `Service Auth` 정책을 사용하고, 해당 경로에 Bypass 또는 일반 사용자 Allow를 두지 않습니다. 전체 사이트의 기존 로그인 규칙을 유지합니다. [Cloudflare 경로 정책](https://developers.cloudflare.com/cloudflare-one/access-controls/policies/app-paths/) · [서비스 토큰](https://developers.cloudflare.com/cloudflare-one/access-controls/service-credentials/service-tokens/)
2. 기존 Cloudflare 경로를 거치지 않고 원본 API에 접근할 수 없는지 확인합니다. Access는 토큰 두 헤더를 검사하고 Axum은 별도의 Bearer 키를 검사합니다. 프록시나 관찰 도구에서 인증 헤더와 JSON 본문을 기록하지 않도록 확인합니다. HTTPS 직접 요청만 사용하고 리디렉션을 따라 자격 증명을 전달하는 옵션을 끕니다.
3. Dot에는 매일 게임별 공식 공지에서 실행할 항목을 수집하고, 위 형식으로 JSON 한 배치를 만들도록 예약합니다. 발신 단계는 환경에서 이미 승인된 HTTP 실행 방법 중 고정 URL과 서버 측 비밀 주입을 지원하는 연결 또는 로컬 실행기에서만 켭니다. Dot에 전달하는 입력은 JSON과 등록 결과로 제한합니다. 발신 측 비밀 저장소에서 `CF_ACCESS_CLIENT_ID`, `CF_ACCESS_CLIENT_SECRET`, `BRIEFING_API_KEY`를 주입합니다. 연결에서 비밀 주입이나 고정 대상이 지원되는지 확인할 수 없다면 Dot은 JSON만 생성하고 승인된 실행기에서 제출합니다. 비밀은 대화, 예약 프롬프트, 저장소, 브라우저 스크립트 또는 실행 로그에 넣지 않습니다. [Dot 예약 작업 안내](https://help.openai.com/en/articles/20001530-getting-started-with-your-dot)

아래 예시는 운영 승인을 받은 실행기에서 비밀 주입 후 실행합니다. 키를 명령줄 인수에 펼치지 않고 헤더를 표준 입력으로 전달합니다.

```sh
set +x
: "${CF_ACCESS_CLIENT_ID:?}" "${CF_ACCESS_CLIENT_SECRET:?}" "${BRIEFING_API_KEY:?}"
printf '%s\n' \
  "CF-Access-Client-Id: ${CF_ACCESS_CLIENT_ID}" \
  "CF-Access-Client-Secret: ${CF_ACCESS_CLIENT_SECRET}" \
  "Authorization: Bearer ${BRIEFING_API_KEY}" \
  'Content-Type: application/json' |
  curl -q --proto '=https' --max-time 15 --silent --show-error --fail-with-body \
    --header @- --data-binary @briefing.json \
    'https://cloud.deepria.com/api/integrations/briefings'
```
