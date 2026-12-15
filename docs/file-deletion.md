# 완료·실패 파일 삭제

파일 목록에서 ready/failed 파일을 영구 삭제한다. 확인창을 취소하면 요청하지 않는다. `DELETE /api/files/{id}`는 본인 파일만 허용하고 ready/failed/deleting 상태를 DB 행 잠금으로 처리한다. 타인은 404, 익명은 401, 다른 Origin은 403이다. pending/uploading/verifying는 기존 업로드 취소를 사용한다.

첫 요청과 중복 요청은 DB에 deleting 의도를 남기고 202를 반환한다. 이미 cancelled인 본인 파일은 204다. 삭제 요청 직후 다운로드와 새 업로드 쓰기는 차단된다. API 중복 요청은 행 잠금으로 처리하고, 작업자 중복은 UUID 경로 제거의 멱등성과 deleting일 때만 갱신하는 DB 조건으로 처리한다. NFS syscall을 기다리는 동안 DB 행 잠금·연결을 잡지 않으며 메모리 큐에 의존하지 않는다.

기존 verify-uploads 작업자가 삭제도 처리한다. API는 NFS를 마운트하지 않고 웹은 읽기 전용이다. 작업자 마운트만 같은 uploads subpath에서 쓰기 가능으로 바꾸고, 기존 tusd와 같은 UID/GID 1000:1000으로 실행한다. 디렉터리 권한 확대·기존 파일 chown은 하지 않는다. 파일 경로는 DB UUID로 만든 본문과 `.info` 두 개뿐이다. 일반 파일인지 검사하고 symlink/디렉터리를 거부한다. 재귀 삭제나 클라이언트 파일명 경로 조합은 하지 않는다. 본문/metadata 중 일부가 이미 없어도 재시도한다. tusd metadata가 사라진 failed 본문도 정리할 수 있다.

두 경로의 부재를 확인한 뒤 조건부 DB UPDATE가 commit되면 cancelled로 바꾸고 quota를 반환한다. 실제 NFS 제거 오류 또는 DB commit 실패 시에는 deleting 상태와 사용량을 유지한다. 완료 바이트 표시도 ready의 SHA-256이 남아 있는 deleting 파일을 포함하므로 삭제 요청만으로 감소하지 않는다. DB 실패 전에 본문만 지워져도 다음 작업자가 없어진 경로를 확인하고 최종 commit할 수 있다. 삭제 파일의 DB tombstone/해시는 보존해 중복 요청과 예약 재시도를 안전하게 처리한다. 열려 있던 다운로드는 계속 끝날 수 있으며 NFS의 물리 블록 반환 시점은 열린 파일 핸들이 닫힐 때까지 지연될 수 있다.

파일 제거 오류는 `delete_error=true`와 10초 뒤 재시도 시각으로 기록한다. 작업자는 2초 검사 루프에서 기한이 지난 항목을 재시도하며 오류가 계속되면 다시 10초를 기다린다. 사용자 화면은 삭제 지연을 표시하고 재시도 버튼으로 기한을 당길 수 있다. 오류의 경로나 내부 내용을 API에 노출하지 않는다. 제거 완료 후 목록에서 사라지고 본인 사용량을 다시 조회한다. 네트워크/401/403/503을 삭제 완료로 처리하지 않는다. 한 화면에 30개보다 많은 미완료 항목이 있어도 순환 조회한다.

휴지통/되돌리기는 없다. 파일 본문 Drive 백업 제외와 DB/설정 백업 정책을 유지한다. 관리자도 이 API로 다른 사용자의 파일을 삭제할 수 없다.

## 배포

migration `202612150002_file_deletion.sql`은 오류·재시도 열과 deleting partial index를 추가한다. 기존 파일 상태/본문/한도를 바꾸지 않으며 추가 DB grants는 없다(기존 files SELECT/UPDATE 사용). 기존 API의 준비 검사는 새 migration 뒤 503이므로 Compose를 저장한 뒤 migration과 새 이미지 Deploy를 같은 작업 창에서 연속 수행한다. 배포 Compose의 verify-uploads 마운트는 RW이며 user 1000:1000, web은 RO, API는 미마운트다. 다른 서비스/네트워크/환경변수/NFS subpath/백업 제외는 유지한다. 서버/외부 UI 작업은 사용자가 실행하며 운영 파일을 자동으로 시험 삭제하지 않는다.

## 로컬 검증

Rust fmt/clippy/단위, 새 PostgreSQL 통합에서 영구 의도·중복 요청·다른 사용자/익명/CSRF 거부, 삭제 전 quota 유지, metadata 오류 후 재시도, unlink 후 DB 갱신 실패/재시도, 2개 작업자 경쟁, failed orphan 본문 정리, 다른 파일 보존, quota 반환 후 새 예약을 확인했다. 실제 제한된 runtime 역할로도 API 요청과 작업자 최종 처리를 확인했다. filesystem 단위 시험은 본문 삭제 후 metadata unlink 오류, 이미 없는 파일, 없는 root, symlink/디렉터리 거부와 지정 파일 외 보존을 포함한다.

웹 lint/typecheck/15개 테스트/build 통과. 합성 API 브라우저에서 삭제 확인 취소, 삭제 지연/재시도 버튼과 사용량 유지, 재시도 후 목록 제거 및 사용량 반환을 확인했다. 브라우저 console error는 없었다. 운영 데이터는 사용하거나 삭제하지 않았다. 실제 tusd·공유 볼륨 오류/재시도·worker 재시작 시험은 CI 결과에 별도로 기록한다.
