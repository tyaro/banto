//! Added languages (Issue #1266 stage 4, ADR-0044): the display languages an
//! admin added besides the catalog's. Only a service built with
//! [`MessageOverridesService::with_languages`] uses any of this.
//!
//! A language is one row of `message_languages`; its texts are the rows of
//! `message_overrides` whose `locale` is its code.
//!
//! # The code
//!
//! [`canonical_language_code`]: a language of 2 or 3 letters, then
//! optionally a script of 4 letters, then optionally a region (2 letters or
//! 3 digits), joined with `-`. Nothing else - no variant, extension or
//! private use - so that the browser's `Intl` takes every stored code. The
//! case is made canonical (`zh-Hans`, `pt-BR`) before it is stored or looked
//! up. A code that is one of the catalog's locales is refused.
//!
//! A language written right to left is refused (the screens are not laid
//! out for it): by the script when the code has one, else by the language
//! (and its region, where the region decides the script). The lists are
//! what ICU 78.3 / CLDR 48 answers for `Intl.Locale(code).maximize()`.
//!
//! # Locking
//!
//! Every change runs in one transaction. On SQLite it is `BEGIN IMMEDIATE`
//! (one writer). On PostgreSQL a removal takes the same table lock on
//! `message_overrides` as a save BEFORE it touches the language's row, and
//! a save reads the language's row `FOR SHARE` after it: both take the two
//! in the same order, so they wait for each other instead of deadlocking,
//! and whichever is second sees what the first committed.
//!
//! A removal compares the texts it was shown with the stored ones
//! ([`MessageLanguageRow::texts_revision`]) under those locks. The table
//! lock (`SHARE ROW EXCLUSIVE`) keeps every other writer of
//! `message_overrides` out until the removal ends - a save, which takes the
//! same lock, and a reset, whose `DELETE` needs `ROW EXCLUSIVE` - so the
//! texts compared are exactly the texts removed.

use super::*;

/// The most languages an admin can add.
pub const MAX_MESSAGE_LANGUAGES: usize = 20;

/// The most characters of a language's name (after trimming).
pub const MAX_LANGUAGE_NAME_CHARS: usize = 60;

/// ISO 639-2 codes that name no single language: uncoded, multiple,
/// undetermined, no linguistic content.
const NOT_A_LANGUAGE: &[&str] = &["mis", "mul", "und", "zxx"];

/// ISO 15924 scripts written right to left.
const RTL_SCRIPTS: &[&str] = &[
    "Adlm", "Arab", "Aran", "Armi", "Avst", "Chrs", "Cprt", "Elym", "Gara", "Hatr", "Hebr", "Hung",
    "Khar", "Lydi", "Mand", "Mani", "Mend", "Merc", "Mero", "Narb", "Nbat", "Nkoo", "Orkh", "Ougr",
    "Palm", "Phli", "Phlp", "Phlv", "Phnx", "Prti", "Rohg", "Samr", "Sarb", "Sidt", "Sogd", "Sogo",
    "Syrc", "Syre", "Syrj", "Syrn", "Thaa", "Yezi",
];

/// Languages whose likely script is one of [`RTL_SCRIPTS`] (sorted).
pub(super) const RTL_LANGUAGES: &[&str] = &[
    "aao", "abh", "abv", "acm", "acq", "acw", "acx", "adf", "ae", "aeb", "aec", "aee", "aeq",
    "afb", "aib", "aii", "aij", "aiq", "ajp", "ajt", "aju", "amw", "apc", "apd", "ar", "ara",
    "arb", "arc", "arq", "ars", "ary", "arz", "ask", "atn", "auj", "auz", "avd", "ave", "avl",
    "ayh", "ayl", "ayn", "ayp", "azb", "bal", "bcc", "bdz", "bej", "bft", "bgn", "bgp", "bhe",
    "bhm", "bhn", "bjf", "bjm", "bqi", "brh", "brk", "bsh", "bsk", "chg", "cja", "ckb", "cld",
    "clh", "czk", "dcc", "def", "deh", "dgl", "div", "dmk", "dml", "drw", "dv", "ecy", "esh", "fa",
    "fas", "fay", "faz", "fia", "fub", "gbz", "ggg", "gha", "ghr", "gig", "gjk", "gju", "glh",
    "glk", "grr", "gwc", "gwf", "gwt", "gzi", "hac", "haz", "hbo", "he", "heb", "hkh", "hnd",
    "hno", "hoh", "hrt", "hrz", "hss", "huy", "isk", "itk", "iw", "jad", "jat", "jbe", "jbn",
    "jdg", "ji", "jnd", "jog", "jpa", "jpr", "jrb", "jye", "kas", "kbu", "kby", "kcy", "kfm",
    "khw", "klj", "kmz", "kqd", "ks", "ktl", "kvx", "kxp", "kzh", "lad", "lah", "lhs", "lki",
    "lrc", "lrk", "lrl", "lsa", "lsd", "lss", "luv", "luz", "mby", "mde", "mey", "mfa", "mfi",
    "mhj", "mid", "mki", "mnj", "mve", "mvy", "myz", "mzb", "mzn", "nli", "nlm", "nqo", "ntz",
    "nyq", "oar", "obm", "odk", "oru", "ota", "otk", "oui", "pal", "pbt", "pbu", "per", "pes",
    "pgd", "phl", "phn", "phr", "phv", "plk", "pmu", "pnb", "prc", "prd", "prs", "prx", "ps",
    "psh", "psi", "pst", "pus", "qxq", "rdb", "rhg", "rmt", "sam", "sbn", "scl", "sd", "sdb",
    "sdf", "sdg", "sdh", "sds", "sgl", "sgr", "sgy", "shd", "shm", "shu", "shv", "siy", "siz",
    "skr", "smp", "smy", "snd", "sog", "sqo", "sqt", "srh", "srz", "ssh", "sts", "swb", "syc",
    "syn", "syr", "tjo", "tks", "tmr", "tnf", "tov", "tra", "trg", "trm", "trw", "ug", "uig", "ur",
    "urd", "ush", "uzs", "vaf", "vgr", "vmh", "wbk", "wlo", "wne", "wni", "wsv", "xco", "xhe",
    "xka", "xkc", "xkj", "xkp", "xld", "xly", "xmn", "xmr", "xna", "xpr", "xsa", "xsd", "xvi",
    "ydd", "ydg", "yhd", "yi", "yid", "yih", "yud", "zba", "zdj", "zrp", "zum",
];

/// `language-REGION` whose likely script is right to left although the
/// language's alone is not (sorted).
pub(super) const RTL_BY_REGION: &[&str] = &[
    "az-IQ", "az-IR", "aze-IQ", "aze-IR", "azj-IQ", "azj-IR", "ha-CM", "ha-SD", "hau-CM", "hau-SD",
    "kaz-AF", "kaz-CN", "kaz-IR", "kaz-MN", "kir-CN", "kk-AF", "kk-CN", "kk-IR", "kk-MN", "kmr-IQ",
    "kmr-IR", "kmr-LB", "ku-IQ", "ku-IR", "ku-LB", "kur-IQ", "kur-IR", "kur-LB", "ky-CN", "may-CC",
    "ms-CC", "msa-CC", "pa-PK", "pan-PK", "tg-PK", "tgk-PK", "und-AE", "und-AF", "und-BH",
    "und-CC", "und-DZ", "und-EG", "und-EH", "und-IL", "und-IQ", "und-IR", "und-JO", "und-KM",
    "und-KW", "und-LB", "und-LY", "und-MA", "und-MR", "und-MV", "und-NT", "und-OM", "und-PK",
    "und-PS", "und-QA", "und-SA", "und-SD", "und-SS", "und-SY", "und-TD", "und-TN", "und-YD",
    "und-YE", "uz-AF", "uzb-AF", "uzn-AF", "zsm-CC",
];

/// `language-REGION` whose likely script is left to right although the
/// language's alone is not (sorted).
pub(super) const LTR_BY_REGION: &[&str] = &[
    "mey-SN", "sd-IN", "snd-IN", "ug-KZ", "ug-MN", "uig-KZ", "uig-MN",
];

/// Why a language is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageLanguageProblem {
    MalformedCode,
    /// The code is one of the catalog's locales.
    StandardLanguage,
    RightToLeft,
    AlreadyExists,
    /// There are [`MAX_MESSAGE_LANGUAGES`] already.
    TooMany,
    EmptyName,
    NameTooLong,
    /// The name holds a control character or a line break.
    InvalidNameCharacter,
    /// The fallback is not one of the catalog's locales.
    UnknownFallback,
}

impl MessageLanguageProblem {
    /// A stable word for the problem (for a caller that shows its own text).
    pub fn code(&self) -> &'static str {
        match self {
            Self::MalformedCode => "malformed_code",
            Self::StandardLanguage => "standard_language",
            Self::RightToLeft => "right_to_left",
            Self::AlreadyExists => "already_exists",
            Self::TooMany => "too_many",
            Self::EmptyName => "empty_name",
            Self::NameTooLong => "name_too_long",
            Self::InvalidNameCharacter => "invalid_name_character",
            Self::UnknownFallback => "unknown_fallback",
        }
    }

    /// The field of the `validation` error (the wire name).
    pub fn field(&self) -> &'static str {
        match self {
            Self::MalformedCode
            | Self::StandardLanguage
            | Self::RightToLeft
            | Self::AlreadyExists
            | Self::TooMany => "code",
            Self::EmptyName | Self::NameTooLong | Self::InvalidNameCharacter => "name",
            Self::UnknownFallback => "fallbackLocale",
        }
    }

    /// The sentence of the `validation` error (Japanese, like every
    /// server-made message).
    pub fn message(&self) -> String {
        match self {
            Self::MalformedCode => {
                "言語コードは「言語-文字体系-地域」の形にしてください（例: fr、zh-Hans、pt-BR）"
                    .to_string()
            }
            Self::StandardLanguage => "標準の言語と同じコードは追加できません".to_string(),
            Self::RightToLeft => "右から左に書く言語には対応していません".to_string(),
            Self::AlreadyExists => "この言語はすでにあります".to_string(),
            Self::TooMany => {
                format!("追加できる言語は{MAX_MESSAGE_LANGUAGES}件までです")
            }
            Self::EmptyName => "言語の名前を入力してください".to_string(),
            Self::NameTooLong => {
                format!("言語の名前は{MAX_LANGUAGE_NAME_CHARS}文字までにしてください")
            }
            Self::InvalidNameCharacter => {
                "言語の名前に使えない文字（改行など）が含まれています".to_string()
            }
            Self::UnknownFallback => {
                "代わりに表示する言語は、標準の言語から選んでください".to_string()
            }
        }
    }
}

fn problems_error(problems: &[MessageLanguageProblem]) -> BantoError {
    BantoError::Validation {
        field_errors: problems
            .iter()
            .map(|problem| FieldError {
                field: problem.field().to_string(),
                message: problem.message(),
            })
            .collect(),
    }
}

fn title_case(subtag: &str) -> String {
    let mut titled = subtag.to_ascii_lowercase();
    if titled.is_char_boundary(1) {
        titled[..1].make_ascii_uppercase();
    }
    titled
}

/// `code` in its canonical case, or why it cannot be a language's code
/// (module doc "The code": the shape, then right to left). Whether it is a
/// catalog locale or already there is the service's to check.
pub fn canonical_language_code(code: &str) -> Result<String, MessageLanguageProblem> {
    use MessageLanguageProblem as P;
    let mut subtags = code.split('-');
    let language = subtags.next().unwrap_or_default();
    if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(P::MalformedCode);
    }
    let language = language.to_ascii_lowercase();
    if NOT_A_LANGUAGE.contains(&language.as_str()) {
        return Err(P::MalformedCode);
    }
    let mut script: Option<String> = None;
    let mut region: Option<String> = None;
    for subtag in subtags {
        let letters = subtag.bytes().all(|b| b.is_ascii_alphabetic());
        let digits = subtag.bytes().all(|b| b.is_ascii_digit());
        if subtag.len() == 4 && letters && script.is_none() && region.is_none() {
            script = Some(title_case(subtag));
        } else if ((subtag.len() == 2 && letters) || (subtag.len() == 3 && digits))
            && region.is_none()
        {
            region = Some(subtag.to_ascii_uppercase());
        } else {
            return Err(P::MalformedCode);
        }
    }
    let right_to_left = match (&script, &region) {
        (Some(script), _) => RTL_SCRIPTS.contains(&script.as_str()),
        (None, Some(region)) => {
            let pair = format!("{language}-{region}");
            RTL_BY_REGION.binary_search(&pair.as_str()).is_ok()
                || (RTL_LANGUAGES.binary_search(&language.as_str()).is_ok()
                    && LTR_BY_REGION.binary_search(&pair.as_str()).is_err())
        }
        (None, None) => RTL_LANGUAGES.binary_search(&language.as_str()).is_ok(),
    };
    if right_to_left {
        return Err(P::RightToLeft);
    }
    let mut canonical = language;
    for subtag in [script, region].into_iter().flatten() {
        canonical.push('-');
        canonical.push_str(&subtag);
    }
    Ok(canonical)
}

/// `code` with the case made canonical and nothing else checked, for looking
/// up a stored language (a code of another shape just finds nothing).
fn lookup_code(code: &str) -> String {
    code.split('-')
        .enumerate()
        .map(|(index, subtag)| match (index, subtag.len()) {
            (0, _) => subtag.to_ascii_lowercase(),
            (_, 4) => title_case(subtag),
            _ => subtag.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("-")
}

fn clean_name(name: &str) -> Result<String, MessageLanguageProblem> {
    use MessageLanguageProblem as P;
    let name = name.trim();
    if name.is_empty() {
        return Err(P::EmptyName);
    }
    if name.chars().count() > MAX_LANGUAGE_NAME_CHARS {
        return Err(P::NameTooLong);
    }
    // U+2028 / U+2029 break a line without being control characters.
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err(P::InvalidNameCharacter);
    }
    Ok(name.to_string())
}

/// One added language, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MessageLanguage {
    pub code: String,
    /// What the language picker shows.
    pub name: String,
    /// The catalog locale shown for a text that has no translation.
    pub fallback_locale: String,
    /// Only a published language is served
    /// ([`MessageOverridesService::delivery`]).
    pub published: bool,
    /// A new random value with every write, never used again - also not by
    /// a language removed and added again with the same code. An update or a
    /// removal names the one it saw.
    pub revision: String,
    pub updated_by: String,
    pub updated_at: String,
}

/// One language of the admin's list: the language and how far it is
/// translated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MessageLanguageRow {
    #[serde(flatten)]
    pub language: MessageLanguage,
    /// Texts of this language that would be served (the rows
    /// [`MessageOverrideStatus::is_served`] is true for).
    pub translated: usize,
    /// Keys that can be translated: the catalog's keys without the excluded
    /// prefixes (a message that is not a string is not in the catalog).
    pub translatable: usize,
    /// Every stored text of this language, also the ones no screen lists
    /// any more (a key the catalog lost, an excluded key): all of them go
    /// with a removal.
    pub stored: usize,
    /// Recognises those texts ([`texts_revision`]): a removal names the one
    /// it saw, next to the language's own revision. A save of a text does
    /// not change the language's row, so `revision` alone would not notice
    /// it.
    pub texts_revision: String,
}

/// What an update sets (all three; the code cannot be changed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageLanguageSettings {
    pub name: String,
    pub fallback_locale: String,
    pub published: bool,
}

/// What a change did to a language, for the audit log: `before` is `None`
/// for an addition, `after` is `None` for a removal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MessageLanguageChange {
    pub code: String,
    pub before: Option<MessageLanguage>,
    pub after: Option<MessageLanguage>,
    /// Texts removed with the language (0 unless it is a removal).
    pub removed_overrides: usize,
}

/// The answer of the admin's list of languages, the same on REST and Tauri.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessageLanguageList {
    pub languages: Vec<MessageLanguageRow>,
}

/// Audit `detail` of one change of a language (an addition, an update or a
/// removal), the same on REST and Tauri (conventions section 1):
/// `{ changes, changesTruncated?, removedOverrides? }`.
///
/// - `changes`: `{ field, before, after }` per value that changed, `field` =
///   `/name`, `/fallbackLocale` or `/published`; a side that does not exist
///   (before an addition, after a removal) is `null`. Only these three are
///   compared: the revision, `updatedBy` and `updatedAt` change with every
///   write and say nothing about what an admin did. Bounded as in
///   [`message_overrides_audit_detail`] ([`diff_paths_clipped`]).
/// - `removedOverrides`: how many texts went with the language; only for a
///   removal.
///
/// An update that changes nothing is written all the same, so it has an
/// empty `changes`.
pub fn message_language_audit_detail(change: &MessageLanguageChange) -> Value {
    fn fields(language: Option<&MessageLanguage>) -> Value {
        let mut map = Map::new();
        if let Some(language) = language {
            map.insert("name".to_string(), json!(language.name));
            map.insert(
                "fallbackLocale".to_string(),
                json!(language.fallback_locale),
            );
            map.insert("published".to_string(), json!(language.published));
        }
        Value::Object(map)
    }
    let clipped = diff_paths_clipped(
        &fields(change.before.as_ref()),
        &fields(change.after.as_ref()),
        &[],
    );
    let mut detail = json!({ "changes": clipped.changes });
    if clipped.truncated {
        detail["changesTruncated"] = json!(true);
    }
    if change.before.is_some() && change.after.is_none() {
        detail["removedOverrides"] = json!(change.removed_overrides);
    }
    detail
}

/// A published language as the screen is served it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PublishedMessageLanguage {
    pub code: String,
    pub name: String,
    pub fallback_locale: String,
}

/// [`MessageOverridesDelivery`] plus the published languages. `languages`
/// is `None` - and not written to the JSON, which is then exactly a
/// [`MessageOverridesDelivery`] - for a service without
/// [`MessageOverridesService::with_languages`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MessageLanguagesDelivery {
    pub fingerprint: String,
    pub overrides: BTreeMap<String, BTreeMap<String, String>>,
    /// Sorted by code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub languages: Option<Vec<PublishedMessageLanguage>>,
}

type LanguageTuple = (String, String, String, bool, String, String, String);

const COLUMNS: &str = "code, name, fallback_locale, published, revision, updated_by, updated_at";

fn language_of(row: LanguageTuple) -> MessageLanguage {
    let (code, name, fallback_locale, published, revision, updated_by, updated_at) = row;
    MessageLanguage {
        code,
        name,
        fallback_locale,
        published,
        revision,
        updated_by,
        updated_at,
    }
}

/// ` FOR SHARE` / ` FOR UPDATE` on PostgreSQL, nothing on SQLite (its
/// writers are already one at a time).
pub(super) fn row_lock_sql(db: &Db, lock: &'static str) -> String {
    match db {
        Db::Sqlite(_) => {
            let _ = lock;
            String::new()
        }
        #[cfg(feature = "postgres")]
        Db::Postgres(_) => format!(" {lock}"),
    }
}

/// See [`MessageLanguage::revision`].
fn new_revision() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// What all stored texts of one language are recognised by
/// ([`MessageLanguageRow::texts_revision`]). `texts` are `(key, text)`, in
/// any order. Lowercase hexadecimal SHA-256 of, per text in the order of the
/// keys' code points: the key's length in bytes (8 bytes, big endian), the
/// key, and the text's own revision ([`MessageOverrideRow::revision`], 16
/// characters). So it changes when a text is added, removed or reworded,
/// also when the count stays the same - and, like a text's revision, not
/// when a text is saved again with the same words.
pub(super) fn texts_revision<'a>(texts: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let sorted: BTreeMap<&str, &str> = texts.into_iter().collect();
    let mut hasher = Sha256::new();
    for (key, text) in sorted {
        hasher.update((key.len() as u64).to_be_bytes());
        hasher.update(key.as_bytes());
        hasher.update(text_revision(text).as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn not_found(code: &str) -> BantoError {
    BantoError::NotFound {
        resource: "message_languages".to_string(),
        id: echo(code),
    }
}

fn revision_conflict(current: &MessageLanguage) -> BantoError {
    BantoError::Conflict {
        message: "確認したあとでこの言語が変更されたため、保存していません".to_string(),
        current: serde_json::to_value(current).ok(),
    }
}

/// A removal that saw other texts than the stored ones. `current` is the
/// language as in [`revision_conflict`]; the texts are read again with the
/// list.
fn texts_conflict(current: &MessageLanguage) -> BantoError {
    BantoError::Conflict {
        message: "確認したあとでこの言語の訳が変更されたため、削除していません".to_string(),
        current: serde_json::to_value(current).ok(),
    }
}

// Leave a transaction with an error.
macro_rules! bail {
    ($tx:ident, $err:expr) => {{
        $tx.rollback().await.map_err(banto_storage::storage_error)?;
        return Err($err);
    }};
}

impl MessageOverridesService {
    fn require_languages(&self) -> Result<(), BantoError> {
        if self.languages {
            return Ok(());
        }
        Err(BantoError::Other(
            "message languages are not enabled (MessageOverridesService::with_languages)"
                .to_string(),
        ))
    }

    fn check_fallback(&self, fallback_locale: &str) -> Option<MessageLanguageProblem> {
        (!self.catalog.has_locale(fallback_locale))
            .then_some(MessageLanguageProblem::UnknownFallback)
    }

    /// The codes of the added languages (a plain read).
    pub(super) async fn language_codes(&self) -> Result<BTreeSet<String>, BantoError> {
        let sql = "SELECT code FROM message_languages";
        let codes: Vec<(String,)> = match &self.db {
            Db::Sqlite(pool) => sqlx::query_as(sql).fetch_all(pool).await,
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query_as(sql).fetch_all(pool).await,
        }
        .map_err(banto_storage::storage_error)?;
        Ok(codes.into_iter().map(|(code,)| code).collect())
    }

    /// The languages and the stored texts as of one moment (one read
    /// transaction), languages sorted by code.
    async fn languages_and_rows(
        &self,
    ) -> Result<(Vec<MessageLanguage>, Vec<StoredRow>), BantoError> {
        // AssertSqlSafe: a fixed string of this module.
        let languages_sql = format!("SELECT {COLUMNS} FROM message_languages");
        macro_rules! read_both {
            ($tx:ident) => {{
                let languages: Vec<LanguageTuple> =
                    sqlx::query_as(sqlx::AssertSqlSafe(languages_sql.clone()))
                        .fetch_all(&mut *$tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                let rows: Vec<StoredRow> = sqlx::query_as(STORED_ROWS_SQL)
                    .fetch_all(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                (languages, rows)
            }};
        }
        let (languages, rows) = match &self.db {
            Db::Sqlite(pool) => {
                // A deferred transaction reads one snapshot from its first
                // statement on.
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                read_both!(tx)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
                    .await
                    .map_err(banto_storage::storage_error)?;
                read_both!(tx)
            }
        };
        let mut languages: Vec<MessageLanguage> = languages.into_iter().map(language_of).collect();
        // Sorted here: the two backends collate differently.
        languages.sort_by(|a, b| a.code.cmp(&b.code));
        Ok((languages, rows))
    }

    /// The added languages, sorted by code, each with how many of its texts
    /// would be served, how many keys can be translated, and how many texts
    /// are stored and what they are recognised by (all read at one moment).
    pub async fn list_languages(&self) -> Result<Vec<MessageLanguageRow>, BantoError> {
        self.require_languages()?;
        let (languages, rows) = self.languages_and_rows().await?;
        let translatable = self
            .catalog
            .keys()
            .filter(|key| !self.is_excluded(key))
            .count();
        let mut translated: BTreeMap<&str, usize> = BTreeMap::new();
        let mut stored: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for (locale, key, text, source_text, _, _) in &rows {
            if self.status_of(locale, key, text, source_text).is_served() {
                *translated.entry(locale.as_str()).or_default() += 1;
            }
            stored
                .entry(locale.as_str())
                .or_default()
                .push((key.as_str(), text.as_str()));
        }
        Ok(languages
            .into_iter()
            .map(|language| {
                let texts = stored.remove(language.code.as_str()).unwrap_or_default();
                MessageLanguageRow {
                    translated: translated.get(language.code.as_str()).copied().unwrap_or(0),
                    translatable,
                    stored: texts.len(),
                    texts_revision: texts_revision(texts),
                    language,
                }
            })
            .collect())
    }

    /// What the screen is served, with the published languages: the texts
    /// of the catalog's locales and of the published languages (the rows in
    /// use, as in [`Self::delivery`]), and the published languages
    /// themselves. Both are read at one moment, so a language is never
    /// listed without the texts it had then. A fallback the catalog no
    /// longer has is served as the base locale.
    ///
    /// Without [`Self::with_languages`]: exactly [`Self::delivery`], and
    /// `languages` is `None`.
    pub async fn delivery_with_languages(&self) -> Result<MessageLanguagesDelivery, BantoError> {
        let (languages, rows) = if self.languages {
            let (languages, rows) = self.languages_and_rows().await?;
            (Some(languages), rows)
        } else {
            (None, self.stored_rows().await?)
        };
        let published: Option<Vec<PublishedMessageLanguage>> = languages.map(|languages| {
            languages
                .into_iter()
                .filter(|language| language.published)
                .map(|language| PublishedMessageLanguage {
                    fallback_locale: if self.catalog.has_locale(&language.fallback_locale) {
                        language.fallback_locale
                    } else {
                        self.catalog.base_locale().to_string()
                    },
                    code: language.code,
                    name: language.name,
                })
                .collect()
        });
        let mut overrides: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (locale, key, text, source_text, _, _) in rows {
            let shown = match &published {
                Some(published) => {
                    self.catalog.has_locale(&locale)
                        || published.iter().any(|language| language.code == locale)
                }
                None => true,
            };
            if shown
                && self
                    .status_of(&locale, &key, &text, &source_text)
                    .is_served()
            {
                overrides.entry(locale).or_default().insert(key, text);
            }
        }
        Ok(MessageLanguagesDelivery {
            fingerprint: self.catalog.fingerprint().to_string(),
            overrides,
            languages: published,
        })
    }

    /// Add a language. It starts unpublished.
    ///
    /// Refused (`validation`, fields `code` / `name` / `fallbackLocale`,
    /// one error per problem - [`MessageLanguageProblem`]) when the code is
    /// not a language's ([`canonical_language_code`]), is a catalog locale
    /// or is there already; when the name, trimmed, is empty, over
    /// [`MAX_LANGUAGE_NAME_CHARS`] or holds a control character; when the
    /// fallback is not a catalog locale; or when there are
    /// [`MAX_MESSAGE_LANGUAGES`] already.
    pub async fn add_language(
        &self,
        code: &str,
        name: &str,
        fallback_locale: &str,
        updated_by: &str,
    ) -> Result<MessageLanguageChange, BantoError> {
        use MessageLanguageProblem as P;
        self.require_languages()?;
        let mut problems = Vec::new();
        let code = match canonical_language_code(code) {
            Ok(code) => {
                // The catalog's `pt-br` and an added `pt-BR` would be one
                // language to the browser.
                if self
                    .catalog
                    .locales()
                    .iter()
                    .any(|locale| locale.eq_ignore_ascii_case(&code))
                {
                    problems.push(P::StandardLanguage);
                }
                code
            }
            Err(problem) => {
                problems.push(problem);
                String::new()
            }
        };
        let name = clean_name(name).unwrap_or_else(|problem| {
            problems.push(problem);
            String::new()
        });
        problems.extend(self.check_fallback(fallback_locale));
        if !problems.is_empty() {
            return Err(problems_error(&problems));
        }

        let dialect = self.db.dialect();
        // AssertSqlSafe: only `COLUMNS`, `dialect.placeholders` and `now_sql`
        // (fixed strings of this crate) are interpolated; values are bound.
        let insert = format!(
            "INSERT INTO message_languages (code, name, fallback_locale, revision, updated_by, updated_at) \
             VALUES ({}, {}) RETURNING {COLUMNS}",
            dialect.placeholders(5),
            now_sql(&self.db),
        );
        macro_rules! insert_one {
            ($tx:ident) => {{
                let existing: Vec<(String,)> = sqlx::query_as("SELECT code FROM message_languages")
                    .fetch_all(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                if existing.iter().any(|(existing,)| *existing == code) {
                    bail!($tx, problems_error(&[P::AlreadyExists]));
                }
                if existing.len() >= MAX_MESSAGE_LANGUAGES {
                    bail!($tx, problems_error(&[P::TooMany]));
                }
                let added: LanguageTuple = sqlx::query_as(sqlx::AssertSqlSafe(insert.clone()))
                    .bind(&code)
                    .bind(&name)
                    .bind(fallback_locale)
                    .bind(new_revision())
                    .bind(updated_by)
                    .fetch_one(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                added
            }};
        }
        let added = match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                insert_one!(tx)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                // One addition at a time, so the count holds.
                sqlx::query("LOCK TABLE message_languages IN SHARE ROW EXCLUSIVE MODE")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                insert_one!(tx)
            }
        };
        Ok(MessageLanguageChange {
            code,
            before: None,
            after: Some(language_of(added)),
            removed_overrides: 0,
        })
    }

    /// Set a language's name, fallback and whether it is published, when
    /// its revision is still `revision` (`conflict` otherwise, `current` =
    /// the language as it is now; `not_found` when there is no such
    /// language). The name and the fallback are checked as in
    /// [`Self::add_language`]. A language can be published with texts still
    /// untranslated (they show in the fallback).
    ///
    /// Like a save of a text, an update that changes nothing is still
    /// written: the revision changes, and `before` and `after` differ only
    /// in the revision and in who and when.
    pub async fn update_language(
        &self,
        code: &str,
        revision: &str,
        settings: &MessageLanguageSettings,
        updated_by: &str,
    ) -> Result<MessageLanguageChange, BantoError> {
        self.require_languages()?;
        let code = lookup_code(code);
        let mut problems = Vec::new();
        let name = clean_name(&settings.name).unwrap_or_else(|problem| {
            problems.push(problem);
            String::new()
        });
        problems.extend(self.check_fallback(&settings.fallback_locale));
        if !problems.is_empty() {
            return Err(problems_error(&problems));
        }

        let dialect = self.db.dialect();
        // AssertSqlSafe: fixed strings and placeholders only (as above).
        let select = format!(
            "SELECT {COLUMNS} FROM message_languages WHERE code = {}{}",
            dialect.placeholder(1),
            row_lock_sql(&self.db, "FOR UPDATE"),
        );
        let update = format!(
            "UPDATE message_languages SET name = {}, fallback_locale = {}, published = {}, \
             revision = {}, updated_by = {}, updated_at = {} WHERE code = {} \
             RETURNING {COLUMNS}",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
            dialect.placeholder(5),
            now_sql(&self.db),
            dialect.placeholder(6),
        );
        macro_rules! update_one {
            ($tx:ident) => {{
                let found: Option<LanguageTuple> =
                    sqlx::query_as(sqlx::AssertSqlSafe(select.clone()))
                        .bind(&code)
                        .fetch_optional(&mut *$tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                let Some(found) = found else {
                    bail!($tx, not_found(&code));
                };
                let before = language_of(found);
                if before.revision != revision {
                    bail!($tx, revision_conflict(&before));
                }
                let after: LanguageTuple = sqlx::query_as(sqlx::AssertSqlSafe(update.clone()))
                    .bind(&name)
                    .bind(&settings.fallback_locale)
                    .bind(settings.published)
                    .bind(new_revision())
                    .bind(updated_by)
                    .bind(&code)
                    .fetch_one(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                (before, language_of(after))
            }};
        }
        let (before, after) = match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                update_one!(tx)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                update_one!(tx)
            }
        };
        Ok(MessageLanguageChange {
            code,
            before: Some(before),
            after: Some(after),
            removed_overrides: 0,
        })
    }

    /// Remove a language AND its texts, in one transaction, when its
    /// revision is still `revision` and its stored texts are still the ones
    /// `texts_revision` recognises ([`MessageLanguageRow::texts_revision`]);
    /// `conflict` otherwise, with nothing removed (`current` = the language
    /// as it is now), `not_found` when there is no such language.
    /// `removed_overrides` is how many texts went with it.
    ///
    /// Both are compared after the locks are taken (module doc "Locking"),
    /// so nothing can write a text of this language between the comparison
    /// and the removal: a save or a reset that runs at the same time either
    /// commits first (the removal is then a `conflict`) or waits and finds
    /// the language gone (a save is refused; a reset finds no row).
    pub async fn remove_language(
        &self,
        code: &str,
        revision: &str,
        texts_revision: &str,
    ) -> Result<MessageLanguageChange, BantoError> {
        self.require_languages()?;
        let code = lookup_code(code);
        let dialect = self.db.dialect();
        // AssertSqlSafe: fixed strings and placeholders only (as above).
        let select = format!(
            "SELECT {COLUMNS} FROM message_languages WHERE code = {}{}",
            dialect.placeholder(1),
            row_lock_sql(&self.db, "FOR UPDATE"),
        );
        let delete_language = format!(
            "DELETE FROM message_languages WHERE code = {}",
            dialect.placeholder(1),
        );
        let select_texts = format!(
            "SELECT key, text FROM message_overrides WHERE locale = {}",
            dialect.placeholder(1),
        );
        let delete_texts = format!(
            "DELETE FROM message_overrides WHERE locale = {}",
            dialect.placeholder(1),
        );
        macro_rules! remove_one {
            ($tx:ident) => {{
                let found: Option<LanguageTuple> =
                    sqlx::query_as(sqlx::AssertSqlSafe(select.clone()))
                        .bind(&code)
                        .fetch_optional(&mut *$tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                let Some(found) = found else {
                    bail!($tx, not_found(&code));
                };
                let before = language_of(found);
                if before.revision != revision {
                    bail!($tx, revision_conflict(&before));
                }
                let texts: Vec<(String, String)> =
                    sqlx::query_as(sqlx::AssertSqlSafe(select_texts.clone()))
                        .bind(&code)
                        .fetch_all(&mut *$tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                let stored = languages::texts_revision(
                    texts
                        .iter()
                        .map(|(key, text)| (key.as_str(), text.as_str())),
                );
                if stored != texts_revision {
                    bail!($tx, texts_conflict(&before));
                }
                sqlx::query(sqlx::AssertSqlSafe(delete_language.clone()))
                    .bind(&code)
                    .execute(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                let removed = sqlx::query(sqlx::AssertSqlSafe(delete_texts.clone()))
                    .bind(&code)
                    .execute(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?
                    .rows_affected();
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                (before, removed)
            }};
        }
        let (before, removed) = match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                remove_one!(tx)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                // The lock a save takes first, taken first here too (module
                // doc "Locking"). It also keeps out a reset (a plain
                // DELETE), and READ COMMITTED reads what was committed while
                // this waited: the texts compared are the texts removed.
                sqlx::query("LOCK TABLE message_overrides IN SHARE ROW EXCLUSIVE MODE")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                remove_one!(tx)
            }
        };
        Ok(MessageLanguageChange {
            code,
            before: Some(before),
            after: None,
            removed_overrides: usize::try_from(removed).unwrap_or(usize::MAX),
        })
    }
}
