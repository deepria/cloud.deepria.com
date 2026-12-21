# Deepria Cloud

`cloud.deepria.com`의 Rust API와 Vue 웹 개발환경입니다. 승인된 GitHub 계정으로 로그인한 뒤 내 메모를 작성하고 편집할 수 있습니다.

## 로컬 실행

Docker와 Compose가 필요합니다. macOS에서 Colima를 사용하는 경우 시작한 Docker 컨텍스트를 선택합니다. 이 작업용 Colima 컨텍스트를 직접 지정하려면 각 명령의 `docker` 뒤에 `--context colima-deepria-cloud`를 붙입니다. Homebrew의 Compose와 Buildx가 Docker에 표시되지 않으면 Docker 설정에 `/opt/homebrew/lib/docker/cli-plugins`를 플러그인 디렉터리로 추가합니다.

처음 한 번 프로젝트 루트에서 빈 `.env.example`을 참고해 로컬 DB 비밀번호를 생성합니다. 기존 `.env`가 있으면 DB 비밀번호를 유지하고 새 `TUS_INTERNAL_TOKEN`에 별도로 생성한 hex 값을 추가합니다.

```sh
(umask 077 && set -C && {
  printf 'LOCAL_DB_PASSWORD=%s\n' "$(openssl rand -hex 24)"
  printf 'TUS_INTERNAL_TOKEN=%s\n' "$(openssl rand -hex 24)"
} > .env)
docker compose up --build -d --wait
```

브라우저에서 <http://127.0.0.1:8080>을 엽니다. 포트가 사용 중이면 `.env`의 `WEB_PORT`를 설정합니다. PostgreSQL과 Rust API는 Compose 내부에서 접근합니다. 로컬 DB 초기화와 앱 스키마는 컨테이너 기동 시 적용되며 데이터는 Compose 볼륨에 남습니다. 서버를 중지하고 컨테이너를 내려도 볼륨은 보존됩니다.

```sh
scripts/smoke.sh
docker compose down
```

`scripts/smoke.sh`에 주소를 넘기면 다른 로컬 포트에서도 점검할 수 있습니다. `/health`는 API 생존 여부를, `/api/ready`는 PostgreSQL 연결 및 현재 스키마·마이그레이션 이력을 보여줍니다. `/api/ready`의 DB 장애 응답은 HTTP 503입니다.

## 코드 변경과 검사

Rust 버전은 `rust-toolchain.toml`, Node 버전은 `.nvmrc`에 고정합니다. Vue에서 변경을 바로 확인하려면 Compose를 실행한 상태에서 아래 명령으로 개발 서버를 엽니다. Vite는 API 요청을 로컬 Nginx로 전달합니다.

```sh
cd apps/web
npm ci
npm run dev
```

브라우저에서 <http://127.0.0.1:5173>을 엽니다. Compose의 포트를 바꿨으면 `CLOUD_API_PROXY`를 해당 로컬 주소로 설정합니다. Rust API를 macOS에서 직접 실행할 때는 `CLOUD_API_PROXY=http://127.0.0.1:3000`을 사용합니다.

인증까지 Vite에서 시험하려면 API의 `PUBLIC_ORIGIN`과 개발용 GitHub OAuth App의 callback URL을 Vite 주소에 맞춥니다. 예를 들어 `http://127.0.0.1:5173/api/auth/github/callback`을 사용합니다.

아래 검사는 프로젝트 루트에서 실행합니다.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
(cd apps/web && npm ci && npm run lint && npm run typecheck && npm test && npm run build)
```

## 로컬 GitHub 로그인과 메모

로컬 개발 전용 GitHub OAuth App의 callback URL은 `http://127.0.0.1:8080/api/auth/github/callback`입니다. 로컬 포트를 변경하면 `PUBLIC_ORIGIN`과 callback URL도 같은 주소로 맞춥니다. `.env`의 `GITHUB_OAUTH_CLIENT_ID`와 `GITHUB_OAUTH_CLIENT_SECRET`에 개발용 자격 증명을 설정한 뒤 Compose를 다시 실행합니다.

시험 계정의 GitHub 숫자 ID를 확인해 등록합니다. 해당 GitHub 계정에 대한 승인 근거를 확인한 뒤 아래 명령의 예시 ID와 표시 이름을 바꿉니다.

```sh
docker compose run --rm --no-deps api provision-github 12345678 '시험 계정'
```

로그인은 GitHub 숫자 ID에 매핑한 승인 계정만 허용합니다. 사용자 화면에서 로그인 수단을 연결하거나 해제하는 기능은 제공자를 추가할 때 설계합니다. 운영 HTTPS에서는 host 전용 Secure/HttpOnly 쿠키를 사용합니다. 로컬 HTTP는 루프백 주소에 한해 허용합니다. GitHub 토큰은 프로필 ID 확인에 사용하며 보관하지 않습니다.

기존 메모는 Markdown 읽기 화면에서 열립니다. 편집을 누르면 읽던 문단에서 편집을 시작하고, 완료를 누르면 저장 후 읽기로 돌아갑니다. 기존 메모는 입력을 멈춘 뒤 800ms 후 자동 저장하며, 새 메모는 완료를 눌러 처음 저장합니다. 미저장 초안은 현재 브라우저에서 이어 쓸 수 있고, 서버 버전과 충돌하면 두 내용을 비교해 선택할 수 있습니다. 편집 중 문법 도구에서 Markdown 예시와 메모 서식을 커서 위치에 삽입할 수 있습니다.

Rust 통합 시험은 빈 PostgreSQL 데이터베이스 `cloud_test`를 사용합니다. 시험 과정에서 스키마와 가상 계정·메모를 생성합니다. 모의 GitHub 서버가 코드 교환과 PKCE를 검증하고 실제 PostgreSQL에서 세션과 소유권을 검증합니다.

```sh
TEST_DATABASE_URL=postgresql://LOCAL_TEST_ROLE@127.0.0.1:5432/cloud_test \
  cargo test --locked oauth_sessions_and_memos_postgres -- --ignored
```

## 로컬 업로드 API

로그인과 동일한 origin에서 `POST /api/files/uploads`에 `request_key`, `original_name`, `size_bytes`를 보내면 `upload_id`를 받습니다. 업로드 경로는 `/uploads/{upload_id}`입니다.

| 요청 | 입력 및 성공 결과 |
| --- | --- |
| POST | `Tus-Resumable: 1.0.0`, 예약 크기와 동일한 `Upload-Length`, 빈 본문. 201과 `Location` |
| HEAD | `Tus-Resumable: 1.0.0`. `Upload-Offset`과 `Upload-Length` 조회 |
| PATCH | `Tus-Resumable: 1.0.0`, `Upload-Offset`, `Content-Type: application/offset+octet-stream`. 한 요청 최대 16 MiB |
| DELETE | `Tus-Resumable: 1.0.0`, 빈 본문. 204와 예약 취소. `ready` 상태는 409 |

쓰기 요청은 같은 origin의 `Origin` 헤더와 세션 쿠키를 사용합니다. 전송이 끝나면 `verifying`으로 전환됩니다. 로컬 Compose의 `verify-uploads` 서비스는 tusd 볼륨을 읽기 전용으로 마운트합니다. 저장된 파일 크기를 확인하고 SHA-256을 스트리밍으로 계산한 뒤, 해시와 `ready` 상태를 PostgreSQL에 함께 저장합니다. 예약 요청을 같은 `request_key`와 입력으로 반복하면 현재 상태를 조회할 수 있습니다.

완료 통지가 유실되면 검증 서비스가 tusd의 `.info` 파일과 저장된 파일 크기를 확인해 완료를 복구합니다. 재시작 시에도 같은 방식으로 처리하며, 중복 통지는 이미 처리한 상태를 바꾸지 않습니다. 완료가 확인된 파일의 종류나 크기가 예상과 다르면 `failed`로 전환하고, 스토리지 읽기 오류가 나면 다음 검사에서 다시 시도합니다.

`scripts/test-tus-local.py`는 `COMPOSE_PROJECT_NAME`이 `cloud-tus-test-`로 시작하는 별도의 Compose 스택에서 실행합니다. 프로젝트와 웹 포트 설정을 해당 스택과 동일하게 지정합니다. 두 개의 시험 세션으로 권한, 실제 tusd 파일의 SHA-256, 완료 통지 중복·유실과 재시작 후 복구, 잘린 파일의 실패 처리, 다운로드 권한과 Range 응답을 확인한 뒤 시험 계정을 정리합니다.

## 로컬 파일 다운로드

`GET /api/files/{file_id}/content`는 로그인한 소유자의 `ready` 파일을 첨부로 전송합니다. `file_id`는 예약 응답의 파일 ID입니다. `HEAD`로 전송 헤더를 조회할 수 있고, `Range`에는 Nginx가 해당 바이트만 `206 Partial Content`로 반환합니다.

Nginx는 tusd 볼륨을 읽기 전용으로 마운트합니다. Rust가 소유권과 파일 상태를 확인한 요청만 Nginx 내부 경로로 위임합니다. 미로그인은 `401`, 다른 계정·준비되지 않은 파일·내부 경로 직접 요청은 `404`입니다. 응답은 `Content-Disposition: attachment`에 UTF-8 원본 파일명과 ASCII 대체 이름을 담고, `Cache-Control: private, no-store`를 사용합니다.

## 환경변수

| 설정 | 사용처 |
| --- | --- |
| `LOCAL_DB_PASSWORD` | 로컬 Compose의 DB 비밀번호. URL에 안전한 무작위 hex 문자열 사용 |
| `WEB_PORT` | 로컬 Nginx 호스트 포트. 기본값 8080 |
| `DATABASE_URL` | API의 필수 PostgreSQL 연결 값. 런타임 역할 사용 |
| `MIGRATION_DATABASE_URL` | `cloud-api migrate` 명령의 필수 PostgreSQL 연결 값. 별도 마이그레이션 역할 사용 |
| `PUBLIC_ORIGIN` | 브라우저 주소. 끝 슬래시 없이 지정. Compose 기본값은 WEB_PORT를 반영 |
| `GITHUB_OAUTH_CLIENT_ID`, `GITHUB_OAUTH_CLIENT_SECRET` | 이 환경 전용 GitHub OAuth App. HTTPS 시작 시 둘 다 필요 |
| `TUS_UPSTREAM_URL` | Rust에서만 접근하는 tusd URL. 로컬 Compose에서 지정 |
| `TUS_INTERNAL_TOKEN` | Rust와 tusd 사이의 업로드 생성·완료 통지 확인용 hex 비밀값 |
| `TUS_UPLOAD_DIR` | `verify-uploads` 서비스가 읽는 tusd FileStore 볼륨의 절대 경로 |
| `CLOUD_API_PROXY` | Vite 로컬 프록시 주소. 기본값 `http://127.0.0.1:8080` |
| `API_BIND` | API 소켓 주소. 기본값 `127.0.0.1:3000`, 컨테이너 기본값 `0.0.0.0:3000` |

시험·운영에서는 플랫폼의 비밀 설정으로 별도 DB 연결 값을 제공하고, 배포 전 마이그레이션 역할로 `cloud-api migrate`를 실행합니다. 런타임 역할에는 `public._sqlx_migrations` 조회, `app` 스키마 사용과 로그인·메모 처리에 필요한 테이블 권한만 부여합니다. 계정 등록 명령은 승인된 운영자만 실행하고, 필요 시 해당 명령에 계정 테이블 쓰기 권한이 있는 운영자 전용 연결 값을 사용합니다. 개발용 Compose는 격리된 개발 DB에서만 동작하도록 구성합니다.

## 관리자 저장 한도

관리자 화면 `/admin/users`에서 사용자별 사용량과 예약 포함 총량을 보고, 총 저장 한도를 설정하거나 무제한으로 해제할 수 있습니다. 기본값은 무제한이며 0은 새 업로드를 중지합니다. 한도를 낮춰도 기존 파일과 이미 접수된 업로드는 보존합니다. 일반 사용자의 관리 API 접근은 거부합니다.

관리자는 운영자 전용 연결의 `cloud-api set-admin <GitHub 숫자 ID> <true|false>`로 기존 승인 계정에 지정합니다. API 런타임 역할에는 관리자 지정 권한을 부여하지 않습니다. [배포 순서와 권한·용량 계산](docs/admin-storage.md)을 따릅니다.


## CI/CD

일반 변경은 기능 브랜치에서 작업하고 검사 후 `main`에 반영합니다. `main`의 CI가 통과하면 검사에 쓴 이미지 자체를 GHCR에 발행하고 `deploy-<SHA>` 릴리스를 승인합니다. 최초 한 번 연결한 VM105 배포 타이머가 digest/리비전·실제 DB와 Compose 계약을 확인해 기존 Coolify 서비스를 배포하고 공개 web/API 리비전까지 확인합니다. 기능마다 Compose 복사나 준비 명령은 필요 없습니다.

DB/권한 SQL이 바뀌면 자동 배포를 보류합니다. 기존 DB/설정 백업과 파일 본문 백업 제외를 유지하며, 스키마 적용은 검토한 별도 절차로 진행합니다. [최초 연결·운영·복구](deploy/cd/README.md)를 따릅니다.
