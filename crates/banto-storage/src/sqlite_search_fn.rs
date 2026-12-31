//! Registers the SQL function `banto_fold` on a SQLite connection (Issue
//! #1357, ADR-0046; docs/design/search-normalization-design.md §7).
//!
//! `banto_fold(x)` is [`banto_core::search_fold::fold`] applied inside SQLite,
//! so a column can be folded with the very function that folds the search
//! word. sqlx has no safe API for registering an SQL function, so this goes
//! through the raw handle and `libsqlite3-sys`.
//!
//! **This is the only file of the crate with `unsafe`** (`lib.rs` denies
//! `unsafe_code`; this module alone allows it). Everything it exports is safe.
//!
//! What the function does with each kind of argument:
//!
//! - `NULL` gives `NULL`.
//! - Text is read by its byte length, so a NUL in the middle does not cut it,
//!   and the result keeps it. What `LIKE` then does with such a text is
//!   another matter: SQLite leaves expressions on strings with embedded NULs
//!   undefined, so a search over them is not promised to agree with the Rust
//!   and TypeScript sides.
//! - A number is first turned into text by SQLite (as `CAST(x AS TEXT)` does).
//! - Bytes that are not UTF-8 (a BLOB, or text that was stored broken) are
//!   read with each invalid sequence replaced by U+FFFD, then folded. The
//!   result is always valid UTF-8 text, so one broken row does not fail a
//!   whole list query. Different broken values can become the same text, and a
//!   search for U+FFFD itself finds them.
//! - When SQLite cannot give the text of the argument (it ran out of memory),
//!   the call is an SQLite error, not `NULL`. So is a result SQLite cannot hold
//!   (`SQLITE_TOOBIG`) and a panic that unwinds. Rust failing to allocate its
//!   own strings, or a build with `panic = "abort"`, stops the process instead.
//!
//! Do not use `banto_fold` in a table definition (index, generated column,
//! trigger, view, `CHECK`): a connection without it - the `sqlite3` shell, the
//! backup verifier - could then no longer write that database (ADR-0046).

#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{c_char, c_int, c_uchar, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, PoisonError};

use libsqlite3_sys as ffi;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{SqliteConnection, SqlitePool};

/// A one-argument SQL function from text to text. A type, not a value, so the
/// C callback is generated per function and needs no user data pointer.
trait TextFunction {
    /// The SQL name.
    const NAME: &'static CStr;
    /// The function. Never sees `NULL`.
    fn apply(text: &str) -> String;
}

struct BantoFold;

impl TextFunction for BantoFold {
    const NAME: &'static CStr = c"banto_fold";

    fn apply(text: &str) -> String {
        banto_core::search_fold::fold(text)
    }
}

/// Registers banto's search functions (today: `banto_fold`) on one SQLite
/// connection.
///
/// [`connect`](crate::sqlite::connect) and
/// [`connect_memory`](crate::sqlite::connect_memory) already do this for
/// every connection of their pool. Call it yourself only for a pool you build
/// on your own, from `after_connect`, so that every physical connection -
/// including the ones the pool opens later - gets the functions:
///
/// ```no_run
/// # async fn open() -> Result<(), sqlx::Error> {
/// use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
///
/// let pool = SqlitePoolOptions::new()
///     .after_connect(|conn, _meta| Box::pin(banto_storage::sqlite::register_search_functions(conn)))
///     .connect_with(SqliteConnectOptions::new().filename("app.sqlite3"))
///     .await?;
/// # Ok(())
/// # }
/// ```
///
/// A connection without them fails a folded search with `no such function:
/// banto_fold` instead of silently matching less. Registering twice is
/// harmless.
///
/// An error here means the connection must not be used. Returned from
/// `after_connect`, it makes sqlx's pool drop that connection, log the error
/// (through `tracing`) and try again until the pool's acquire timeout, so the
/// caller sees `PoolTimedOut`: the connection is never handed out without the
/// functions, but the reason is only in the log. (`connect` and
/// `connect_memory` report the reason themselves.) The only causes are SQLite
/// running out of memory or a misuse on banto's side.
pub async fn register_search_functions(conn: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    register::<BantoFold>(conn).await
}

async fn register<F: TextFunction>(conn: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    let mut handle = conn.lock_handle().await?;
    let db = handle.as_raw_handle().as_ptr();
    // SAFETY:
    // - `db` is the live `sqlite3*` of this connection. `handle` holds sqlx's
    //   lock on it until the end of this function, so no statement runs on it
    //   meanwhile and it is not closed under us.
    // - `F::NAME` is a NUL-terminated string; SQLite copies it.
    // - `call::<F>` has the signature SQLite expects for `xFunc`, is a plain
    //   function (it lives as long as the program) and uses no user data, so
    //   the user data pointer is null and there is no destructor to give.
    // - `xStep`/`xFinal` are null, as they must be for a scalar function.
    let rc = unsafe {
        ffi::sqlite3_create_function_v2(
            db,
            F::NAME.as_ptr(),
            1,
            ffi::SQLITE_UTF8 | ffi::SQLITE_DETERMINISTIC | ffi::SQLITE_INNOCUOUS,
            std::ptr::null_mut(),
            Some(call::<F>),
            None,
            None,
            None,
        )
    };
    if rc == ffi::SQLITE_OK {
        return Ok(());
    }
    let name = F::NAME.to_string_lossy();
    let detail = match handle.last_error() {
        Some(err) => format!(": {err}"),
        None => String::new(),
    };
    // `Protocol` prints the text as it is (no prefix), so it can be quoted
    // again by `connect_pool_with`.
    Err(sqlx::Error::Protocol(format!(
        "could not register the SQLite function {name} (result code {rc}){detail}"
    )))
}

/// Opens a pool whose every physical connection (the first one and any opened
/// later) has the search functions, for [`crate::sqlite::connect`] and
/// [`crate::sqlite::connect_memory`].
pub(crate) async fn connect_pool(options: SqliteConnectOptions) -> Result<SqlitePool, sqlx::Error> {
    connect_pool_with::<BantoFold>(SqlitePoolOptions::new(), options).await
}

/// [`connect_pool`] for any function and pool options (the tests use a
/// function SQLite refuses and a short timeout).
///
/// sqlx's pool answers a failed `after_connect` by retrying until the acquire
/// timeout and then reports only `PoolTimedOut`. The reason is kept here so a
/// failed open says why.
async fn connect_pool_with<F: TextFunction + 'static>(
    pool_options: SqlitePoolOptions,
    options: SqliteConnectOptions,
) -> Result<SqlitePool, sqlx::Error> {
    let failure = Arc::new(Mutex::new(None::<String>));
    let seen = Arc::clone(&failure);
    let opened = pool_options
        .after_connect(move |conn, _meta| {
            let seen = Arc::clone(&seen);
            Box::pin(async move {
                let registered = register::<F>(conn).await;
                if let Err(err) = &registered {
                    *seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(err.to_string());
                }
                registered
            })
        })
        .connect_with(options)
        .await;
    let reason = failure
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    match (opened, reason) {
        (Ok(pool), _) => Ok(pool),
        (Err(err), Some(reason)) => Err(sqlx::Error::Configuration(
            format!("{reason} (the pool then gave up: {err})").into(),
        )),
        (Err(err), None) => Err(err),
    }
}

/// Why the argument could not be read.
enum ReadError {
    /// Not exactly one argument. SQLite never does this for a function
    /// registered with one argument; checked so `argv` is never read blindly.
    Arity,
    /// SQLite could not produce the text (out of memory).
    NoMemory,
    /// SQLite reported a negative length.
    Length,
}

/// The `xFunc` of `F`: reads the one argument, applies `F`, sets the result.
///
/// # Safety
///
/// Only SQLite may call this, as the `xFunc` of a function registered by
/// [`register`]: `ctx` is the call's context and `argv` points to `argc`
/// valid protected values, all alive until this returns.
unsafe extern "C" fn call<F: TextFunction>(
    ctx: *mut ffi::sqlite3_context,
    argc: c_int,
    argv: *mut *mut ffi::sqlite3_value,
) {
    // A panic must not unwind into C. Everything that can panic (reading the
    // bytes into a `Cow`, `F::apply`) is inside the closure. (A failed Rust
    // allocation aborts the process; it is not a panic to catch.) The
    // closure only borrows the raw pointers, so there is no state a panic
    // could leave half-changed.
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's contract is exactly `read_argument`'s, and the
        // bytes are used only inside this closure - before `call` returns and
        // with no other call on the value in between.
        let bytes = unsafe { read_argument(argc, argv) }?;
        Ok::<_, ReadError>(bytes.map(|bytes| F::apply(&String::from_utf8_lossy(bytes))))
    }));
    match outcome {
        Ok(Ok(Some(text))) => {
            // SAFETY: `ctx` is this call's context (caller's contract).
            unsafe { set_text(ctx, &text) }
        }
        Ok(Ok(None)) => {
            // SAFETY: `ctx` is this call's context.
            unsafe { ffi::sqlite3_result_null(ctx) }
        }
        Ok(Err(ReadError::NoMemory)) => {
            // SAFETY: `ctx` is this call's context.
            unsafe { ffi::sqlite3_result_error_nomem(ctx) }
        }
        Ok(Err(ReadError::Arity)) => {
            // SAFETY: `ctx` is this call's context.
            unsafe {
                set_error(
                    ctx,
                    c"banto-storage: a search function takes exactly one argument",
                )
            }
        }
        Ok(Err(ReadError::Length)) => {
            // SAFETY: `ctx` is this call's context.
            unsafe {
                set_error(
                    ctx,
                    c"banto-storage: SQLite reported a negative text length",
                )
            }
        }
        Err(payload) => {
            // Dropping a panic payload can itself panic; leaking this one small
            // box (on a path that is a bug anyway) cannot.
            std::mem::forget(payload);
            // SAFETY: `ctx` is this call's context.
            unsafe { set_error(ctx, c"banto-storage: a search function panicked") }
        }
    }
}

/// Reads the one argument as bytes: `None` for SQL `NULL`, otherwise SQLite's
/// UTF-8 text form of the value (not validated - a BLOB or broken text comes
/// through as it is).
///
/// # Safety
///
/// `argv` must point to `argc` valid protected `sqlite3_value`s. The returned
/// slice is SQLite's own buffer: it is valid only until the next call on that
/// value or until the SQL function returns, whichever comes first, so the
/// caller must not keep it longer (the lifetime `'a` is not checked).
unsafe fn read_argument<'a>(
    argc: c_int,
    argv: *mut *mut ffi::sqlite3_value,
) -> Result<Option<&'a [u8]>, ReadError> {
    if argc != 1 || argv.is_null() {
        return Err(ReadError::Arity);
    }
    // SAFETY: `argv` points to `argc == 1` values, so reading the first is in
    // bounds.
    let value = unsafe { *argv };

    // The type is asked first: after a conversion (`sqlite3_value_text`
    // below) SQLite leaves `sqlite3_value_type` undefined. Knowing the value
    // is not NULL is also what tells a NULL from a failed read below.
    // SAFETY: `value` is a valid protected value.
    if unsafe { ffi::sqlite3_value_type(value) } == ffi::SQLITE_NULL {
        return Ok(None);
    }

    // The order SQLite documents as the safe one: `sqlite3_value_text` (which
    // may convert the value and move its buffer), and only then
    // `sqlite3_value_bytes`, which then is the length of that very text.
    // SAFETY: `value` is a valid protected value.
    let text = unsafe { ffi::sqlite3_value_text(value) };
    if text.is_null() {
        // Not NULL (checked above), so a null pointer is a failed conversion:
        // out of memory. Reported, never passed off as NULL or as "".
        return Err(ReadError::NoMemory);
    }
    // SAFETY: `value` is a valid protected value.
    let len = unsafe { ffi::sqlite3_value_bytes(value) };
    let len = usize::try_from(len).map_err(|_| ReadError::Length)?;

    // SAFETY: `text` is non-null and points to `len` initialized bytes owned
    // by SQLite (the length is the byte count without the terminator, so an
    // embedded NUL is simply one of the bytes). They stay put until the next
    // call on `value` or the end of the SQL function; the caller keeps to
    // that. `u8` has no alignment or validity requirement, and `len` fits
    // `isize` because it came from a non-negative `c_int`.
    Ok(Some(unsafe { std::slice::from_raw_parts(text, len) }))
}

/// Sets the result of the call to `text`.
///
/// # Safety
///
/// `ctx` must be the context of the SQL function call in progress.
unsafe fn set_text(ctx: *mut ffi::sqlite3_context, text: &str) {
    let Ok(len) = u64::try_from(text.len()) else {
        // SAFETY: `ctx` is the call's context.
        unsafe { ffi::sqlite3_result_error_toobig(ctx) };
        return;
    };
    // An empty `String` has a dangling pointer; give SQLite a real one.
    let start = if text.is_empty() {
        c"".as_ptr()
    } else {
        text.as_ptr().cast::<c_char>()
    };
    // SAFETY:
    // - `start` points to `len` readable bytes of valid UTF-8, matching the
    //   declared encoding.
    // - The 64-bit entry point takes the length as it is (nothing is cut to a
    //   C `int`); a text beyond SQLite's limit becomes `SQLITE_TOOBIG`.
    // - The length is given, so SQLite does not look for a NUL, and a NUL
    //   inside the text is kept.
    // - `SQLITE_TRANSIENT` makes SQLite copy the bytes before this returns, so
    //   `text` may be dropped right after.
    unsafe {
        ffi::sqlite3_result_text64(
            ctx,
            start,
            len,
            ffi::SQLITE_TRANSIENT(),
            ffi::SQLITE_UTF8 as c_uchar,
        )
    }
}

/// Makes the call fail with `message`.
///
/// # Safety
///
/// `ctx` must be the context of the SQL function call in progress.
unsafe fn set_error(ctx: *mut ffi::sqlite3_context, message: &'static CStr) {
    // SAFETY: `message` is NUL-terminated and `-1` tells SQLite to read up to
    // the terminator; SQLite copies it.
    unsafe { ffi::sqlite3_result_error(ctx, message.as_ptr(), -1) }
}

#[cfg(test)]
#[path = "sqlite_search_fn_tests.rs"]
#[deny(unsafe_code)]
mod tests;
