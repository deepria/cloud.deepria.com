# 사용자 저장 한도 관리

관리자는 `/admin/users`에서 사용자별 업로드 완료 용량, 사용·예약 합계, 파일/예약 개수와 한도를 확인하고 변경한다. 최근 50개 변경 이력에는 대상 사용자, 변경 전/후 한도, 관리자와 시각이 표시된다. 일반 사용자에게는 관리 메뉴가 없으며 관리자 API 직접 요청도 403이다.

기존 사용자의 한도는 기본 `NULL`(무제한)이다. 0은 새 업로드 예약을 차단하고, 양의 정수 바이트는 사용자별 총 한도다. 화면에서는 GiB를 입력한다. 한도를 낮춰도 파일을 삭제하지 않으며 기존 예약의 재시도·이어 올리기는 허용한다. 파일당 기존 10 GiB 상한은 유지한다. 동시 업로드 개수 정책이나 파일 자동 삭제는 이번 변경에서 추가하지 않는다.

사용·예약 합계는 `cancelled` 이외 파일의 선언 크기를 센다. pending/uploading/verifying/ready/deleting과, 본문이 남아 있을 수 있는 failed를 포함한다. 취소가 실제 저장소 삭제를 확인한 뒤 cancelled로 바뀌어야 용량이 해제된다. 완료 파일/실패 파일의 삭제 화면은 별도 파일 기능 작업 범위다. 한도가 낮아져도 이미 저장된 데이터는 보존된다.

새 예약과 한도 변경은 같은 사용자 행을 `FOR NO KEY UPDATE`로 잠근다. 동시 예약도 한도를 초과하지 않으며 관리자 변경은 버전 번호로 덮어쓰기를 막는다. 동일 한도 재저장은 버전을 올리거나 변경 이력을 추가하지 않는다. 파일 본문의 백업 제외 정책은 변경하지 않는다.

## 배포

1. 변경 전 DB/설정 백업과 새 이미지의 CI 성공을 확인한다. 마이그레이션 뒤 구 API의 엄격한 준비 검사가 503이 되므로 DB 변경·권한 부여·새 이미지 배포를 같은 창에서 연속 수행한다.
2. 운영자 전용 `MIGRATION_DATABASE_URL`로 새 이미지의 `cloud-api migrate`를 실행한다. 추가 버전은 `202612150001`이다. 기존 메모/파일 본문을 수정하거나 지우지 않는다. 새 is_admin은 모두 false, 사용자별 한도는 무제한이다.
3. `deploy/admin-storage-grants.sql`을 cloud_stage에서 DB 운영자 역할로 실행한다. 런타임 cloud_stage_api에는 users의 한도/버전 열 UPDATE와 변경 이력 SELECT/INSERT만 추가한다. is_admin/active 수정 권한은 주지 않는다. 기존의 광범위한 계정 수정 권한이 발견되면 자동으로 바꾸지 않고 중단한다. 이 권한은 일반 업로드 예약의 사용자 행 잠금에도 필요하다.
4. 운영자 전용 마이그레이션 연결 값으로 **기존 승인 계정**에 관리자 권한을 부여한다. `set-admin`은 새 계정을 생성하지 않는다.

   ```sh
   docker run --rm --network coolify --env-file /private/migration.env \
     NEW_API_IMAGE set-admin GITHUB_NUMERIC_ID true
   ```

   숫자 ID는 운영 DB의 GitHub oauth_accounts와 현재 승인 계정을 대조한다. 표시 이름이나 이메일로 계정을 추측하지 않는다. 권한 회수는 같은 명령의 마지막 값을 false로 바꾼다. 마이그레이션 자격 증명은 채팅·로그에 출력하지 않고 작업 후 임시 env 파일을 제거한다.
5. 새 API·웹 이미지를 배포한다. 기존 DB/OAuth/TUS/NFS 설정과 파일 본문 백업 제외는 유지한다. 배포 후 기존 로그인 세션에서도 `/api/me`의 is_admin이 새로 조회된다. 관리자 메뉴에서 목록·한도 변경과 일반 사용자 차단을 확인한다. 운영 사용자 한도는 관리자가 선택하기 전까지 무제한이다.

이 문서의 명령은 실행 예시다. 운영 DB 마이그레이션·권한·관리자 지정·배포는 아직 실행하지 않았다. 새 스키마 이후 구 이미지로만 되돌리면 준비 검사가 통과하지 않으므로 원본 DB 복원 없이 스키마와 호환되는 이미지로 복구한다.

## 검증

- Rust fmt/clippy/단위 검사와 신선한 격리 PostgreSQL의 OAuth·메모·예약·관리 통합 시험.
- 통합 시험: 관리자 권한 부여/회수, 일반·익명·타 origin 차단, 누락/음수/소수/범위 밖 입력 거부, 낙관적 버전 충돌, 무제한/0/한도 하향, 예약 재시도, 병렬 예약 합계, 취소·실패·다른 사용자 합계, 변경 이력, 최소 권한 역할의 관리자 API/예약 및 is_admin/active 쓰기 거부.
- 웹 lint/typecheck/test/build. 관리 한도의 무제한/0/소수 GiB/잘못된 값과 버전 포함 요청을 확인한다.

## 2026-12-15 구현 검증 기록

Rust fmt/clippy/단위, 신선한 PostgreSQL 18.7의 OAuth/메모/파일 예약/관리자·quota 통합 검사, 최소 권한 역할 및 실제 set-admin CLI를 통과했다. 기존 다섯 스키마에 사용자/메모/ready 파일 기록을 먼저 만든 뒤 새 스키마를 적용하는 업그레이드 시험도 통과했다. 운영 grants SQL은 quota 열만 UPDATE할 수 있음을 확인하고 광범위한 사용자 열 UPDATE 권한이 있으면 중단하는 것을 확인했다.

Node 24.22.3에서 웹 lint/typecheck/6개 테스트/build/npm audit를 통과했다. 합성 API를 연결한 브라우저에서는 실제 숫자 입력·저장·무제한 전환·변경 이력 갱신을 확인했다. 이 과정에서 Vue 숫자 입력의 number/string 처리를 수정했다. 합성 API/개발 서버/테스트 DB는 검증 후 정리한다. 운영 자료를 쓰는 브라우저 시험은 하지 않았다.

기존 보안 검사를 통과하기 위해 lockfile의 serde_json을 1.0.157, cross-spawn을 7.1.2, minimatch를 11.0.13으로 패치했다. 근거: [RustSec serde_json](https://rustsec.org/advisories/RUSTSEC-2026-0650), [cross-spawn](https://github.com/advisories/GHSA-w3gc-668g-rf8f), [minimatch](https://github.com/advisories/GHSA-3924-r96c-gp9w). Cargo audit는 취약점 없이 종료했으나 기존 chrono 유지보수 및 yanked 의존성 경고 6개는 남아 있다. 이를 해결하기 위한 광범위한 의존성 교체는 이번 기능에서 수행하지 않았다.
