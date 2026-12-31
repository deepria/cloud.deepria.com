use axum::{
    extract::{FromRequestParts, rejection::JsonRejection},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};

use crate::{RequestId, api_error};

pub(crate) enum Error {
    Unauthorized,
    FolderMissing,
    FolderFileUnavailable,
    FolderConflict,
    FolderRequestConflict,
    FolderNameConflict,
    FolderChildConflict,
    FolderCapacity,
    FolderDepth,
    TaskMissing,
    TaskGroupMissing,
    TaskConflict,
    TaskRequestConflict,
    TaskCapacity,
    BriefingDisabled,
    BriefingUnauthorized,
    BriefingTargetMissing,
    Forbidden,
    Missing,
    Conflict,
    PreferenceConflict,
    Invalid,
    TooLarge,
    RequestTooLarge,
    FileTooLarge,
    FileMissing,
    FileNotDeletable,
    ReservationConflict,
    UploadMissing,
    UserMissing,
    StorageLimitConflict,
    StorageQuotaExceeded,
    Unavailable,
}

impl Error {
    pub(crate) fn response(self, id: RequestId) -> Response {
        use StatusCode as Status;
        let (status, code, message) = match self {
            Self::BriefingDisabled => (
                Status::NOT_FOUND,
                "not_found",
                "요청한 경로를 찾을 수 없습니다.",
            ),
            Self::BriefingUnauthorized => (
                Status::UNAUTHORIZED,
                "integration_unauthorized",
                "연동 인증이 필요합니다.",
            ),
            Self::BriefingTargetMissing => (
                Status::CONFLICT,
                "briefing_target_unavailable",
                "브리핑 대상 계정 또는 분류를 사용할 수 없습니다.",
            ),
            Self::TaskMissing => (
                Status::NOT_FOUND,
                "task_not_found",
                "할 일을 찾을 수 없습니다.",
            ),
            Self::TaskGroupMissing => (
                Status::NOT_FOUND,
                "task_group_not_found",
                "그룹을 찾을 수 없습니다.",
            ),
            Self::TaskConflict => (
                Status::CONFLICT,
                "task_version_conflict",
                "다른 화면에서 할 일이나 그룹이 변경됐습니다. 최신 목록을 확인해 주세요.",
            ),
            Self::TaskRequestConflict => (
                Status::CONFLICT,
                "task_request_conflict",
                "같은 요청 키로 다른 변경을 보낼 수 없습니다. 목록을 확인한 뒤 다시 시도해 주세요.",
            ),
            Self::TaskCapacity => (
                Status::UNPROCESSABLE_ENTITY,
                "task_capacity",
                "할 일은 1,000개, 그룹은 100개까지 보관할 수 있습니다. 불필요한 항목을 정리해 주세요.",
            ),
            Self::FolderFileUnavailable => (
                Status::CONFLICT,
                "file_move_unavailable",
                "삭제 중인 파일은 이동할 수 없습니다.",
            ),
            Self::FolderMissing => (
                Status::NOT_FOUND,
                "folder_not_found",
                "폴더를 찾을 수 없습니다.",
            ),
            Self::FolderConflict => (
                Status::CONFLICT,
                "folder_version_conflict",
                "다른 화면에서 폴더나 파일 위치가 변경됐습니다. 최신 목록을 확인해 주세요.",
            ),
            Self::FolderRequestConflict => (
                Status::CONFLICT,
                "folder_request_conflict",
                "같은 요청 키로 다른 변경을 보낼 수 없습니다.",
            ),
            Self::FolderNameConflict => (
                Status::CONFLICT,
                "folder_name_conflict",
                "같은 위치에 같은 이름의 폴더가 있습니다.",
            ),
            Self::FolderChildConflict => (
                Status::CONFLICT,
                "folder_child_conflict",
                "상위 위치에 같은 이름의 하위 폴더가 있습니다. 이름을 바꾼 뒤 다시 삭제해 주세요.",
            ),
            Self::FolderCapacity => (
                Status::UNPROCESSABLE_ENTITY,
                "folder_capacity",
                "폴더는 계정당 500개까지 만들 수 있습니다.",
            ),
            Self::FolderDepth => (
                Status::UNPROCESSABLE_ENTITY,
                "folder_depth",
                "폴더는 16단계까지 만들 수 있습니다.",
            ),
            Self::Unauthorized => (Status::UNAUTHORIZED, "unauthorized", "로그인이 필요합니다."),
            Self::Forbidden => (
                Status::FORBIDDEN,
                "forbidden",
                "이 요청은 허용되지 않습니다.",
            ),
            Self::Missing => (Status::NOT_FOUND, "not_found", "메모를 찾을 수 없습니다."),
            Self::Conflict => (
                Status::CONFLICT,
                "version_conflict",
                "메모가 다른 곳에서 수정됐습니다.",
            ),
            Self::PreferenceConflict => (
                Status::CONFLICT,
                "preference_version_conflict",
                "다른 기기에서 설정이 변경됐습니다. 최신 설정을 확인해 주세요.",
            ),
            Self::Invalid => (
                Status::UNPROCESSABLE_ENTITY,
                "invalid_input",
                "입력값을 확인해 주세요.",
            ),
            Self::TooLarge => (
                Status::PAYLOAD_TOO_LARGE,
                "too_large",
                "메모가 너무 큽니다.",
            ),
            Self::RequestTooLarge => (
                Status::PAYLOAD_TOO_LARGE,
                "request_too_large",
                "요청 본문이 너무 큽니다.",
            ),
            Self::FileTooLarge => (
                Status::PAYLOAD_TOO_LARGE,
                "file_too_large",
                "파일 크기 제한을 초과했습니다.",
            ),
            Self::FileNotDeletable => (
                Status::CONFLICT,
                "file_not_deletable",
                "이 상태의 파일은 삭제할 수 없습니다. 진행 중인 업로드는 업로드 취소를 사용해 주세요.",
            ),
            Self::FileMissing => (
                Status::NOT_FOUND,
                "file_not_found",
                "파일을 찾을 수 없습니다.",
            ),
            Self::ReservationConflict => (
                Status::CONFLICT,
                "reservation_conflict",
                "같은 요청 키에 다른 업로드 예약이 있습니다.",
            ),
            Self::UploadMissing => (
                Status::NOT_FOUND,
                "upload_not_found",
                "업로드를 찾을 수 없습니다.",
            ),
            Self::UserMissing => (
                Status::NOT_FOUND,
                "user_not_found",
                "사용자를 찾을 수 없습니다.",
            ),
            Self::StorageLimitConflict => (
                Status::CONFLICT,
                "storage_limit_conflict",
                "저장 한도가 다른 곳에서 변경됐습니다. 새로고침 후 다시 시도해 주세요.",
            ),
            Self::StorageQuotaExceeded => (
                Status::CONFLICT,
                "storage_quota_exceeded",
                "저장 용량 한도를 초과했습니다. 관리자에게 문의해 주세요.",
            ),
            Self::Unavailable => (
                Status::SERVICE_UNAVAILABLE,
                "service_unavailable",
                "잠시 후 다시 시도해 주세요.",
            ),
        };
        api_error(status, code, message, id)
    }
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Unavailable
    }
}

impl From<JsonRejection> for Error {
    fn from(error: JsonRejection) -> Self {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::Invalid
        }
    }
}

pub(crate) type ResultResponse = Result<Response, Failure>;

pub(crate) struct Failure {
    error: Error,
    id: RequestId,
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        self.error.response(self.id)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Context(pub(crate) RequestId);

impl<S: Send + Sync> FromRequestParts<S> for Context {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<RequestId>()
            .copied()
            .map(Self)
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl Context {
    pub(crate) fn fail(self, error: impl Into<Error>) -> Failure {
        Failure {
            error: error.into(),
            id: self.0,
        }
    }
}
