use sqlx::PgPool;
use std::{fs, io, path::Path};
use uuid::Uuid;

// The worker alone has a writable upload mount. API calls only persist intent.
// Keep the charge until both exact UUID paths are absent; no directory traversal,
// recursive removal, or client-supplied path is used.
fn remove_payload(root: &Path, id: Uuid) -> io::Result<()> {
    remove_with(root, id, |path| fs::remove_file(path))
}

fn remove_with(
    root: &Path,
    id: Uuid,
    mut unlink: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let root_metadata = fs::symlink_metadata(root)?;
    if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
        return Err(io::Error::other("upload root is not a regular directory"));
    }
    let body = root.join(id.to_string());
    let info = root.join(format!("{id}.info"));
    for path in [&body, &info] {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
            Ok(_) => return Err(io::Error::other("refusing non-regular upload entry")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for path in [&body, &info] {
        match unlink(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for path in [&body, &info] {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => return Err(io::Error::other("upload entry still exists")),
        }
    }
    Ok(())
}

pub(crate) async fn scan(db: &PgPool, root: &Path) -> Result<(), sqlx::Error> {
    // Bounded work per verification cycle; another worker skips locked rows.
    for _ in 0..32 {
        let mut tx = db.begin().await?;
        let candidate = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT f.id, u.id FROM app.files f JOIN app.uploads u ON u.file_id = f.id
             WHERE f.status = 'deleting' AND (f.delete_retry_at IS NULL OR f.delete_retry_at <= now())
             ORDER BY f.delete_retry_at NULLS FIRST, f.id LIMIT 1 FOR UPDATE OF f SKIP LOCKED",
        ).fetch_optional(&mut *tx).await?;
        let Some((file, upload)) = candidate else {
            return Ok(());
        };
        let root = root.to_owned();
        let result = tokio::task::spawn_blocking(move || remove_payload(&root, upload)).await;
        if matches!(result, Ok(Ok(()))) {
            sqlx::query("UPDATE app.files SET status = 'cancelled', delete_error = false, delete_retry_at = NULL WHERE id = $1 AND status = 'deleting'")
                .bind(file).execute(&mut *tx).await?;
        } else {
            // No raw filesystem path/error is returned to users. The durable row
            // remains charged and a retry works after partial unlink or restart.
            tracing::warn!(upload_id = %upload, "file deletion incomplete; retry scheduled");
            sqlx::query("UPDATE app.files SET delete_error = true, delete_retry_at = now() + interval '10 seconds' WHERE id = $1 AND status = 'deleting'")
                .bind(file).execute(&mut *tx).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("cloud-file-delete-{}", Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn partial_unlink_retry_missing_entries_and_scope() {
        let f = Fixture::new();
        let id = Uuid::new_v4();
        let body = f.0.join(id.to_string());
        let info = f.0.join(format!("{id}.info"));
        fs::write(&body, b"payload").unwrap();
        fs::write(&info, b"metadata").unwrap();
        fs::write(f.0.join("keep"), b"other file").unwrap();
        let mut count = 0;
        assert!(
            remove_with(&f.0, id, |p| {
                count += 1;
                if count == 2 {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    fs::remove_file(p)
                }
            })
            .is_err()
        );
        assert!(!body.exists());
        assert!(info.exists());
        remove_payload(&f.0, id).unwrap();
        remove_payload(&f.0, id).unwrap();
        assert!(!info.exists());
        assert_eq!(fs::read(f.0.join("keep")).unwrap(), b"other file");
        assert!(remove_payload(&f.0.join("missing-root"), id).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_directories_without_touching_the_other_path() {
        use std::os::unix::fs::symlink;
        let f = Fixture::new();
        let id = Uuid::new_v4();
        let body = f.0.join(id.to_string());
        let info = f.0.join(format!("{id}.info"));
        let outside = f.0.join("keep");
        fs::write(&outside, b"preserve").unwrap();
        fs::write(&body, b"body").unwrap();
        symlink(&outside, &info).unwrap();
        assert!(remove_payload(&f.0, id).is_err());
        assert!(body.exists());
        assert_eq!(fs::read(&outside).unwrap(), b"preserve");
        fs::remove_file(&info).unwrap();
        fs::create_dir(&info).unwrap();
        assert!(remove_payload(&f.0, id).is_err());
        assert!(body.exists());
        let alias = f.0.join("alias");
        symlink(&f.0, &alias).unwrap();
        assert!(remove_payload(&alias, id).is_err());
    }
}
