//! The trash (Issue #1361) on the table the app's REAL migrations make: the
//! standard set here (`migrations-sqlite/0026_trash.sql`); the joiner set
//! calls [`round_trip_on`] from `joiner_set_tests.rs`. The service's own
//! rules are tested in `banto-admin-services` (whose tests re-state the DDL),
//! and the PostgreSQL arms in `tests/pg_smoke.rs`.

use std::time::{Duration, SystemTime};

use banto_admin_services::trash::{
    self, PurgedRow, TrashEntry, TrashService, TrashedRow, PURGE_GRACE_HOURS, RETENTION_DAYS,
};
use banto_core::{BantoError, ListParams};
use banto_storage::Db;

const RESOURCE: &str = "trash_tests";

async fn put(db: &Db, entries: &[TrashEntry]) -> Result<Vec<i64>, BantoError> {
    match db {
        Db::Sqlite(pool) => {
            let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
            let ids = trash::put_on_sqlite(&mut tx, RESOURCE, Some("alice"), entries).await?;
            tx.commit().await.map_err(banto_storage::storage_error)?;
            Ok(ids)
        }
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => {
            let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
            let ids = trash::put_on_postgres(&mut tx, RESOURCE, Some("alice"), entries).await?;
            tx.commit().await.map_err(banto_storage::storage_error)?;
            Ok(ids)
        }
    }
}

async fn take(db: &Db, ids: &[i64]) -> Result<Vec<TrashedRow>, BantoError> {
    match db {
        Db::Sqlite(pool) => {
            let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
            let rows = trash::take_on_sqlite(&mut tx, RESOURCE, ids).await?;
            tx.commit().await.map_err(banto_storage::storage_error)?;
            Ok(rows)
        }
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => {
            let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
            let rows = trash::take_on_postgres(&mut tx, RESOURCE, ids).await?;
            tx.commit().await.map_err(banto_storage::storage_error)?;
            Ok(rows)
        }
    }
}

/// Put, list, take, purge and expire on `db` (a database the app's
/// migrations made). Leaves no row behind.
pub(crate) async fn round_trip_on(db: &Db) {
    let service = TrashService::new(db.clone());
    let entry = |id: &str, title: &str| TrashEntry {
        resource_id: id.to_string(),
        title: title.to_string(),
        snapshot: serde_json::json!({ "id": id, "name": title }),
    };
    let ids = put(
        db,
        &[
            entry("1", "Widget"),
            entry("2", "Gadget"),
            entry("3", "Gizmo"),
        ],
    )
    .await
    .expect("put");
    let (gadget, gizmo) = (ids[1], ids[2]);
    // One row per record (the unique index of the app's own migration).
    assert!(matches!(
        put(db, &[entry("1", "Widget again")]).await,
        Err(BantoError::Storage(_))
    ));
    // Deleted, restored, deleted again: a new id, and the first one is gone.
    take(db, &[ids[0]]).await.expect("restore");
    let widget = put(db, &[entry("1", "Widget again")])
        .await
        .expect("put again")[0];
    assert!(!ids.contains(&widget));

    let listed = service
        .list(ListParams {
            search: Some("g".to_string()),
            ..Default::default()
        })
        .await
        .expect("list");
    let mine: Vec<i64> = listed
        .rows
        .iter()
        .filter(|row| row.resource == RESOURCE)
        .map(|row| row.id)
        .collect();
    assert_eq!(mine.len(), 3, "{listed:?}");
    assert!(mine.contains(&widget) && mine.contains(&gadget) && mine.contains(&gizmo));

    assert!(matches!(
        take(db, &[ids[0]]).await,
        Err(BantoError::NotFound { .. })
    ));
    let taken = take(db, &[widget]).await.expect("take");
    assert_eq!(taken[0].title, "Widget again");
    assert_eq!(taken[0].snapshot["name"], "Widget again");
    assert_eq!(taken[0].deleted_by.as_deref(), Some("alice"));

    // A purge: marked (`purging_at`), pending, finished.
    let now = SystemTime::now();
    let grace = Duration::from_secs(PURGE_GRACE_HOURS * 60 * 60);
    let marked = service
        .begin_purge(&[gadget], now)
        .await
        .expect("begin_purge");
    assert_eq!(
        marked,
        [PurgedRow {
            id: gadget,
            resource: RESOURCE.to_string(),
            resource_id: "2".to_string(),
        }]
    );
    assert!(matches!(
        take(db, &[gadget]).await,
        Err(BantoError::NotFound { .. })
    ));
    let pending = service.pending_purges().await.expect("pending_purges");
    assert!(pending.contains(&marked[0]));
    // Kept for the grace period, then deleted.
    assert_eq!(
        service.finish_purge(&[gadget], now).await.expect("finish"),
        0
    );
    let finished = service.finish_purge(&[gadget], now + grace).await;
    assert_eq!(finished.expect("finish"), 1);

    // The last row is not expired now, and is a day past the period.
    let expired = service.begin_purge_expired(now).await.expect("expired");
    assert!(expired.iter().all(|row| row.id != gizmo));
    let later = now + Duration::from_secs((RETENTION_DAYS + 1) * 24 * 60 * 60);
    let expired = service.begin_purge_expired(later).await.expect("expired");
    assert!(expired.iter().any(|row| row.id == gizmo));
    let finished = service.finish_purge(&[gizmo], later + grace).await;
    assert_eq!(finished.expect("finish"), 1);
    assert!(matches!(
        take(db, &[gizmo]).await,
        Err(BantoError::NotFound { .. })
    ));
}

#[tokio::test]
async fn the_trash_works_on_the_standard_set() {
    let dir = tempfile::tempdir().unwrap();
    let db = crate::db::init_db(dir.path().join("app.sqlite3"))
        .await
        .expect("init_db");
    round_trip_on(&db).await;
    if let Some(pool) = db.as_sqlite() {
        pool.close().await;
    }
}
