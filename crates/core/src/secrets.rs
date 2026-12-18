//! `ulb secrets:init`: the secrets of a fresh single-host installation,
//! written once into a volume that Compose mounts read-only into the other
//! services. Existing files are never overwritten (`okf/ops/docker.md`).

/// One secret file to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFile {
    /// File name inside the secrets directory.
    pub name: &'static str,
    /// Content, without a trailing line break.
    pub content: String,
}

/// Where the application reaches its database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Database<'a> {
    /// Host name, e.g. the Compose service `db`.
    pub host: &'a str,
    /// Database and user name.
    pub name: &'a str,
}

const HEX: &[u8; 16] = b"0123456789abcdef";
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0xf)]])
        .map(char::from)
        .collect()
}

/// Standard base64 with padding.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |acc, (index, byte)| acc | u32::from(*byte) << (16 - 8 * index));
        for index in 0..4 {
            if index <= chunk.len() {
                let sextet = (triple >> (18 - 6 * index)) & 0x3f;
                out.push(char::from(BASE64[sextet as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The files that are missing: the application key, the database password
/// and the database URL built from it. `exists` says whether a file is
/// already there; `key` and `password` are 32 random bytes each.
///
/// When only one of the password file and the URL file exists, `None` is
/// returned: the installation is inconsistent and needs a person, because
/// a new password would not match the initialised database.
#[must_use]
pub fn missing(
    exists: impl Fn(&str) -> bool,
    key: &[u8; 32],
    password: &[u8; 32],
    database: &Database<'_>,
) -> Option<Vec<SecretFile>> {
    let mut files = Vec::new();
    if !exists("app_key") {
        files.push(SecretFile {
            name: "app_key",
            content: format!("base64:{}", base64(key)),
        });
    }
    match (exists("db_password"), exists("database_url")) {
        (true, true) => {}
        (true, false) | (false, true) => return None,
        (false, false) => {
            let password = hex(password);
            let Database { host, name } = database;
            files.push(SecretFile {
                name: "database_url",
                content: format!("postgres://{name}:{password}@{host}:5432/{name}"),
            });
            files.push(SecretFile {
                name: "db_password",
                content: password,
            });
        }
    }
    Some(files)
}

/// The runtime login of the application (#147): `<name>_app`, a member of
/// the NOLOGIN role `ulb_runtime` that owns nothing. `db:runtime-login`
/// creates it from these files after the migrations.
#[must_use]
pub fn runtime_login(database: &Database<'_>) -> String {
    format!("{}_app", database.name)
}

/// The missing files of the runtime login: its password and the URL the
/// application and the worker connect with. `None` when only one of the
/// two exists, as for the migrating account's pair.
#[must_use]
pub fn missing_runtime(
    exists: impl Fn(&str) -> bool,
    password: &[u8; 32],
    database: &Database<'_>,
) -> Option<Vec<SecretFile>> {
    match (exists("runtime_db_password"), exists("runtime_database_url")) {
        (true, true) => Some(Vec::new()),
        (true, false) | (false, true) => None,
        (false, false) => {
            let password = hex(password);
            let login = runtime_login(database);
            let Database { host, name } = database;
            Some(vec![
                SecretFile {
                    name: "runtime_database_url",
                    content: format!("postgres://{login}:{password}@{host}:5432/{name}"),
                },
                SecretFile {
                    name: "runtime_db_password",
                    content: password,
                },
            ])
        }
    }
}

/// The live server's application id (#277), the same in the app and the
/// server; not a secret.
pub const LIVE_APP_ID: &str = "ulb";

/// The missing files of the live server (#277): the key and secret the app
/// and the Pusher-compatible server share, and the password of Redis,
/// through which the server scales. Each stands alone: a file written anew
/// counts for both sides at their next start; Redis holds no data to keep.
#[must_use]
pub fn missing_live(exists: impl Fn(&str) -> bool, random: [&[u8; 32]; 3]) -> Vec<SecretFile> {
    let [key, secret, password] = random;
    [
        // The key is public (browsers send it); 16 bytes are enough to name the app.
        ("live_app_key", hex(&key[..16])),
        ("live_app_secret", hex(secret)),
        ("redis_password", hex(password)),
    ]
    .into_iter()
    .filter(|(name, _)| !exists(name))
    .map(|(name, content)| SecretFile { name, content })
    .collect()
}

/// Every file [`write_missing`] writes into a fresh directory, in order.
/// `cargo xtask compose-secrets` checks that Compose reads no other file
/// from the secrets volume.
pub const FILES: &[&str] = &[
    "app_key",
    "database_url",
    "db_password",
    "runtime_database_url",
    "runtime_db_password",
    "live_app_key",
    "live_app_secret",
    "redis_password",
];

/// A reader of secret files outside the app image (#598), each with a group
/// of its own, so one compromised reader cannot read another's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// The PostgreSQL server.
    Db,
    /// Redis and the live server.
    Live,
}

/// The group of [`Reader::Db`], through Compose `group_add`.
pub const DB_GROUP: u32 = 65531;

/// The group of [`Reader::Live`], through Compose `group_add`.
pub const LIVE_GROUP: u32 = 65533;

impl Reader {
    /// The group id of this reader.
    #[must_use]
    pub const fn gid(self) -> u32 {
        match self {
            Self::Db => DB_GROUP,
            Self::Live => LIVE_GROUP,
        }
    }
}

/// The group id of each [`Reader`], as `secrets:init` hands files out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Groups {
    /// The group of [`Reader::Db`].
    pub db: u32,
    /// The group of [`Reader::Live`].
    pub live: u32,
}

impl Groups {
    /// The groups of the Compose installation.
    pub const COMPOSE: Self = Self {
        db: DB_GROUP,
        live: LIVE_GROUP,
    };

    /// The group id of `reader`.
    #[must_use]
    pub const fn of(&self, reader: Reader) -> u32 {
        match reader {
            Reader::Db => self.db,
            Reader::Live => self.live,
        }
    }
}

/// Who may read a secret file (#598): handed out per consumer, not per
/// volume; nothing is world-readable. The owner is the app image's user,
/// which runs `secrets:init`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only the app image (0400).
    Owner,
    /// The app image and one [`Reader`], through its group (0440).
    Group(Reader),
}

impl Access {
    /// The file mode of this access.
    #[must_use]
    pub const fn mode(self) -> u32 {
        match self {
            Self::Owner => 0o400,
            Self::Group(_) => 0o440,
        }
    }
}

/// The access of each file of [`FILES`], in the same order.
pub const ACCESS: &[(&str, Access)] = &[
    ("app_key", Access::Owner),
    ("database_url", Access::Owner),
    // Read by the PostgreSQL server (owner role), through its group.
    ("db_password", Access::Group(Reader::Db)),
    ("runtime_database_url", Access::Owner),
    ("runtime_db_password", Access::Owner),
    ("live_app_key", Access::Group(Reader::Live)),
    ("live_app_secret", Access::Group(Reader::Live)),
    ("redis_password", Access::Group(Reader::Live)),
];

/// The access of a secret file; `None` for a name `secrets:init` does not write.
#[must_use]
pub fn access(name: &str) -> Option<Access> {
    ACCESS.iter().find(|(file, _)| *file == name).map(|(_, access)| *access)
}

/// The error of a group this process may not hand a file to: names the file
/// and what the service needs. Failing closed beats a secret left in the
/// wrong group.
fn group_denied(error: &std::io::Error, name: &str, gid: u32) -> std::io::Error {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        std::io::Error::new(
            error.kind(),
            format!("cannot hand {name} to group {gid}: the service needs `group_add` of {gid} ({error})"),
        )
    } else {
        std::io::Error::new(error.kind(), format!("{name}: {error}"))
    }
}

/// The error of a mode this process may not set: a file restored as
/// another user (root from a backup, say) names its owner.
fn mode_denied(error: &std::io::Error, name: &str, uid: u32) -> std::io::Error {
    let hint = if error.kind() == std::io::ErrorKind::PermissionDenied {
        format!(", owned by {uid}: it must belong to the user of `secrets:init`")
    } else {
        String::new()
    };
    std::io::Error::new(error.kind(), format!("{name}: {error}{hint}"))
}

/// Sets every existing file of [`FILES`] in `dir` to the mode of its
/// [`access`], and [`Access::Group`] files to the group of their reader
/// when `groups` is given; returns the names whose mode or group changed.
/// Repairs installations written before #598, when every file was 0444.
///
/// # Errors
///
/// Fails when a file's metadata cannot be read or changed.
pub fn tighten(dir: &std::path::Path, groups: Option<&Groups>) -> std::io::Result<Vec<&'static str>> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mut changed = Vec::new();
    for &(name, access) in ACCESS {
        let file = match std::fs::File::open(dir.join(name)) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let meta = file.metadata()?;
        let mut touched = false;
        if meta.mode() & 0o777 != access.mode() {
            file.set_permissions(std::fs::Permissions::from_mode(access.mode()))
                .map_err(|error| mode_denied(&error, name, meta.uid()))?;
            touched = true;
        }
        if let (Access::Group(reader), Some(groups)) = (access, groups) {
            let gid = groups.of(reader);
            if meta.gid() != gid {
                std::os::unix::fs::fchown(&file, None, Some(gid)).map_err(|error| group_denied(&error, name, gid))?;
                touched = true;
            }
        }
        if touched {
            changed.push(name);
        }
    }
    Ok(changed)
}

/// 32 bytes from the kernel's random source.
///
/// # Errors
///
/// Fails when `/dev/urandom` cannot be read.
pub fn random32() -> std::io::Result<[u8; 32]> {
    use std::io::Read;
    // Read into a Vec: a zero-filled array as buffer reads as a hard-coded
    // key to CodeQL (rust/hard-coded-cryptographic-value).
    let mut bytes = Vec::with_capacity(32);
    std::fs::File::open("/dev/urandom")?.take(32).read_to_end(&mut bytes)?;
    bytes
        .try_into()
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "short read from /dev/urandom"))
}

/// Why `secrets:init` wrote nothing or stopped.
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    /// Only one of `db_password` and `database_url` exists, or of
    /// `runtime_db_password` and `runtime_database_url`.
    #[error(
        "only one of db_password and database_url (or of runtime_db_password and runtime_database_url) exists; restore the other or remove both and the database volume"
    )]
    HalfDatabase,
    /// Reading random bytes or writing a file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Gives the file `handle`, just created for `file`, its access and
/// content; the group is set before any content is written.
fn fill(mut handle: std::fs::File, file: &SecretFile, access: Access, groups: Option<&Groups>) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    // Past the umask.
    handle.set_permissions(std::fs::Permissions::from_mode(access.mode()))?;
    if let (Access::Group(reader), Some(groups)) = (access, groups) {
        let gid = groups.of(reader);
        std::os::unix::fs::fchown(&handle, None, Some(gid)).map_err(|error| group_denied(&error, file.name, gid))?;
    }
    handle.write_all(file.content.as_bytes())
}

/// Writes the missing secret files into `dir` (created if needed) with the
/// mode of their [`access`], [`Access::Group`] files with the group of their
/// reader when `groups` is given, and returns their names. Existing files are never touched;
/// a file that appears meanwhile makes the write fail, not overwrite.
///
/// # Errors
///
/// See [`InitError`].
pub fn write_missing(
    dir: &std::path::Path,
    random: impl Fn() -> std::io::Result<[u8; 32]>,
    database: &Database<'_>,
    groups: Option<&Groups>,
) -> Result<Vec<&'static str>, InitError> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(dir)?;
    let mut files =
        missing(|name| dir.join(name).exists(), &random()?, &random()?, database).ok_or(InitError::HalfDatabase)?;
    files.extend(missing_runtime(|name| dir.join(name).exists(), &random()?, database).ok_or(InitError::HalfDatabase)?);
    files.extend(missing_live(
        |name| dir.join(name).exists(),
        [&random()?, &random()?, &random()?],
    ));
    let mut written: Vec<&'static str> = Vec::new();
    // Fail closed and repeatable: no file of this call stays behind, an empty
    // one or `database_url` without its `db_password` included, which the
    // next start would take as written or as half a secret.
    let undo = |created: &[&str]| {
        for name in created {
            let _ = std::fs::remove_file(dir.join(name));
        }
    };
    for file in files {
        let Some(access) = access(file.name) else {
            undo(&written);
            return Err(std::io::Error::other(format!("{} has no access", file.name)).into());
        };
        // A file that appeared meanwhile is not ours: the call fails, the file stays.
        let handle = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(access.mode())
            .open(dir.join(file.name))
        {
            Ok(handle) => handle,
            Err(error) => {
                undo(&written);
                return Err(error.into());
            }
        };
        written.push(file.name);
        if let Err(error) = fill(handle, &file, access, groups) {
            undo(&written);
            return Err(error.into());
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn fresh_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ulb-secrets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn random_bytes_differ_between_calls() {
        let (first, second) = (random32().unwrap(), random32().unwrap());
        assert_ne!(first, second);
        assert_ne!(first, [0; 32]);
        assert_ne!(first, [1; 32]);
    }

    #[test]
    fn write_missing_creates_read_only_files_once() {
        let dir = fresh_dir("once");
        let written = write_missing(&dir, || Ok([7; 32]), &DB, None).unwrap();
        assert_eq!(written, FILES);
        let key = std::fs::read_to_string(dir.join("app_key")).unwrap();
        assert_eq!(key, format!("base64:{}", base64(&[7; 32])));
        let mode = std::fs::metadata(dir.join("db_password")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o440, "the database's password is for its group only");
        let mode = std::fs::metadata(dir.join("app_key")).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o777,
            0o400,
            "only the app image reads the application key (#598)"
        );
        let again = write_missing(&dir, || Ok([9; 32]), &DB, None).unwrap();
        assert_eq!(again, Vec::<&str>::new());
        assert_eq!(std::fs::read_to_string(dir.join("app_key")).unwrap(), key);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn mode_of(path: &std::path::Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn names_with(wanted: Access) -> Vec<&'static str> {
        ACCESS
            .iter()
            .filter(|(_, access)| *access == wanted)
            .map(|(name, _)| *name)
            .collect()
    }

    #[test]
    fn access_modes() {
        assert_eq!(Access::Owner.mode(), 0o400);
        assert_eq!(Access::Group(Reader::Db).mode(), 0o440);
        assert_eq!(Access::Group(Reader::Live).mode(), 0o440);
    }

    #[test]
    fn every_reader_has_a_group_of_its_own() {
        assert_eq!(Reader::Db.gid(), DB_GROUP);
        assert_eq!(Reader::Live.gid(), LIVE_GROUP);
        assert_ne!(
            DB_GROUP, LIVE_GROUP,
            "one compromised reader must not read another's files"
        );
        // 65532 is the app image's user and group.
        for reader in [Reader::Db, Reader::Live] {
            assert_ne!(reader.gid(), 65532, "{reader:?}");
            assert_eq!(Groups::COMPOSE.of(reader), reader.gid());
        }
        let groups = Groups { db: 11, live: 22 };
        assert_eq!((groups.of(Reader::Db), groups.of(Reader::Live)), (11, 22));
    }

    #[test]
    fn the_access_table() {
        let names: Vec<&str> = ACCESS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, FILES, "one entry per file, in the order of FILES");
        assert_eq!(
            names_with(Access::Owner),
            ["app_key", "database_url", "runtime_database_url", "runtime_db_password"]
        );
        assert_eq!(names_with(Access::Group(Reader::Db)), ["db_password"]);
        assert_eq!(
            names_with(Access::Group(Reader::Live)),
            ["live_app_key", "live_app_secret", "redis_password"]
        );
        let looked_up: Vec<_> = ACCESS.iter().map(|(name, _)| access(name)).collect();
        let listed: Vec<_> = ACCESS.iter().map(|(_, wanted)| Some(*wanted)).collect();
        assert_eq!(looked_up, listed);
        assert_eq!(access("db_pass"), None);
        assert_eq!(access(""), None);
    }

    /// The class of #598: a secret handed out per volume instead of per
    /// consumer. Every file actually written, a future one included, is
    /// closed to other users (no "other" bit at all) and has the mode of its
    /// entry in `ACCESS`.
    #[test]
    fn no_written_secret_is_readable_by_other_users() {
        let dir = fresh_dir("class");
        write_missing(&dir, random32, &DB, None).unwrap();
        let mut seen = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let mode = mode_of(&entry.path());
            assert!(mode == 0o400 || mode == 0o440, "{name} has mode {mode:o}");
            assert_eq!(mode & 0o007, 0, "{name} has an other bit");
            let wanted = access(&name).unwrap_or_else(|| panic!("{name} has no entry in ACCESS"));
            assert_eq!(mode, wanted.mode(), "{name}");
            seen.push(name);
        }
        seen.sort_unstable();
        let mut files = FILES.to_vec();
        files.sort_unstable();
        assert_eq!(seen, files);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn create_with_mode(path: &std::path::Path, mode: u32) {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(path)
            .unwrap();
        // Past the umask.
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn tighten_repairs_files_written_before_598_once() {
        let dir = fresh_dir("tighten");
        std::fs::create_dir_all(&dir).unwrap();
        for name in FILES {
            create_with_mode(&dir.join(name), 0o444);
        }
        // Not a secret of `secrets:init`: left alone.
        create_with_mode(&dir.join("other"), 0o444);
        let changed = tighten(&dir, None).unwrap();
        assert_eq!(changed, FILES, "nothing stays world-readable, db_password included");
        for name in FILES {
            assert_eq!(mode_of(&dir.join(name)), access(name).unwrap().mode(), "{name}");
        }
        assert_eq!(mode_of(&dir.join("other")), 0o444);
        assert_eq!(tighten(&dir, None).unwrap(), Vec::<&str>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tighten_skips_missing_files_and_opens_none() {
        let dir = fresh_dir("tighten-some");
        std::fs::create_dir_all(&dir).unwrap();
        create_with_mode(&dir.join("app_key"), 0o600);
        create_with_mode(&dir.join("db_password"), 0o400);
        create_with_mode(&dir.join("redis_password"), 0o440);
        assert_eq!(tighten(&dir, None).unwrap(), ["app_key", "db_password"]);
        assert_eq!(mode_of(&dir.join("app_key")), 0o400);
        assert_eq!(mode_of(&dir.join("db_password")), 0o440);
        assert_eq!(mode_of(&dir.join("redis_password")), 0o440);
        assert!(!dir.join("database_url").exists(), "tighten writes no file");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The ids of the test process: its user and the groups it may hand a
    /// file to (root: any).
    fn process_ids() -> (u32, Vec<u32>) {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let field = |key: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(|id| id.parse::<u32>().ok())
                .collect::<Vec<_>>()
        };
        (field("Uid:").get(1).copied().unwrap_or(1), field("Groups:"))
    }

    /// Two groups the test process may hand a file to, other than the group
    /// a new file gets anyway: root may use any gid, otherwise the
    /// supplementary groups. Falls back to the default group where there is
    /// none (weaker: the group is then not observable).
    fn two_groups(default: u32) -> Groups {
        let (uid, supplementary) = process_ids();
        if uid == 0 {
            return Groups {
                db: DB_GROUP,
                live: LIVE_GROUP,
            };
        }
        let mut others = supplementary.into_iter().filter(|gid| *gid != default);
        let db = others.next().unwrap_or(default);
        let live = others.next().unwrap_or(db);
        Groups { db, live }
    }

    fn default_group(dir: &std::path::Path) -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::create_dir_all(dir).unwrap();
        create_with_mode(&dir.join("probe"), 0o400);
        let default = std::fs::metadata(dir.join("probe")).unwrap().gid();
        std::fs::remove_file(dir.join("probe")).unwrap();
        default
    }

    #[test]
    fn group_files_get_the_group_of_their_reader() {
        use std::os::unix::fs::MetadataExt;
        let dir = fresh_dir("group");
        let default = default_group(&dir);
        let groups = two_groups(default);
        write_missing(&dir, random32, &DB, Some(&groups)).unwrap();
        let gids: Vec<(&str, u32)> = ACCESS
            .iter()
            .map(|(name, _)| (*name, std::fs::metadata(dir.join(name)).unwrap().gid()))
            .collect();
        let wanted: Vec<(&str, u32)> = ACCESS
            .iter()
            .map(|(name, access)| match access {
                Access::Owner => (*name, default),
                Access::Group(reader) => (*name, groups.of(*reader)),
            })
            .collect();
        assert_eq!(gids, wanted);
        assert_ne!(names_with(Access::Group(Reader::Db)), Vec::<&str>::new());
        assert_ne!(names_with(Access::Group(Reader::Live)), Vec::<&str>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tighten_hands_group_files_to_the_group_of_their_reader() {
        use std::os::unix::fs::MetadataExt;
        // An installation written before #598: the group is set afterwards.
        let dir = fresh_dir("group-tighten");
        let default = default_group(&dir);
        let groups = two_groups(default);
        create_with_mode(&dir.join("db_password"), 0o440);
        create_with_mode(&dir.join("redis_password"), 0o440);
        create_with_mode(&dir.join("app_key"), 0o400);
        let changed = tighten(&dir, Some(&groups)).unwrap();
        let mut expected = Vec::new();
        if groups.db != default {
            expected.push("db_password");
        }
        if groups.live != default {
            expected.push("redis_password");
        }
        assert_eq!(changed, expected, "the mode was right, the group not");
        let gid = |name: &str| std::fs::metadata(dir.join(name)).unwrap().gid();
        assert_eq!(gid("db_password"), groups.db);
        assert_eq!(gid("redis_password"), groups.live);
        assert_eq!(gid("app_key"), default);
        assert_eq!(tighten(&dir, Some(&groups)).unwrap(), Vec::<&str>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Fail closed: a group the process is not a member of is an error that
    /// names the file and the `group_add` it needs, not a silent skip.
    #[test]
    fn a_group_the_process_is_not_in_fails_closed() {
        let (uid, supplementary) = process_ids();
        let dir = fresh_dir("group-denied");
        let default = default_group(&dir);
        let foreign = 4_000_000_001;
        if uid == 0 || supplementary.contains(&foreign) || default == foreign {
            // Root may hand a file to any group: nothing to observe.
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        let groups = Groups {
            db: foreign,
            live: foreign,
        };
        create_with_mode(&dir.join("db_password"), 0o440);
        let error = tighten(&dir, Some(&groups)).unwrap_err().to_string();
        assert!(error.contains("db_password"), "{error}");
        assert!(error.contains("group_add"), "{error}");
        assert!(error.contains(&foreign.to_string()), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
        let dir = fresh_dir("group-denied-write");
        let error = write_missing(&dir, random32, &DB, Some(&groups))
            .unwrap_err()
            .to_string();
        assert!(error.contains("group_add"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A failed start leaves no file of its own behind: with `database_url`
    /// kept and `db_password` gone, every later start would refuse the
    /// installation as half a database secret, the password lost.
    #[test]
    fn a_failed_write_leaves_nothing_of_its_own_and_can_be_repeated() {
        let (uid, supplementary) = process_ids();
        let dir = fresh_dir("group-denied-clean");
        let default = default_group(&dir);
        let foreign = 4_000_000_001;
        if uid == 0 || supplementary.contains(&foreign) || default == foreign {
            // Root may hand a file to any group: nothing fails.
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        // Kept from an earlier start: never removed.
        std::fs::write(dir.join("app_key"), "kept").unwrap();
        let groups = Groups {
            db: foreign,
            live: foreign,
        };
        write_missing(&dir, random32, &DB, Some(&groups)).unwrap_err();
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, ["app_key"], "database_url must go with db_password");
        assert_eq!(std::fs::read_to_string(dir.join("app_key")).unwrap(), "kept");
        let written = write_missing(&dir, random32, &DB, None).unwrap();
        assert_eq!(written, &FILES[1..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_denied_mode_names_the_owner_of_the_file() {
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let error = mode_denied(&denied, "app_key", 0);
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(
            error.to_string().starts_with("app_key: ")
                && error
                    .to_string()
                    .ends_with(", owned by 0: it must belong to the user of `secrets:init`"),
            "{error}"
        );
        let other = std::io::Error::other("disk gone");
        assert_eq!(mode_denied(&other, "app_key", 0).to_string(), "app_key: disk gone");
    }

    #[test]
    fn tighten_fails_on_any_error_but_a_missing_file() {
        // A file where the directory should be: opening `<file>/app_key` fails
        // with "not a directory", which must not count as a missing secret.
        let dir = fresh_dir("not-a-dir");
        std::fs::write(&dir, "x").unwrap();
        let error = tighten(&dir, None).unwrap_err();
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound, "{error}");
        std::fs::remove_file(&dir).unwrap();
    }

    #[test]
    fn write_missing_refuses_half_a_database_secret() {
        let dir = fresh_dir("half");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("db_password"), "x").unwrap();
        let error = write_missing(&dir, || Ok([7; 32]), &DB, None).unwrap_err();
        assert!(matches!(error, InitError::HalfDatabase), "{error}");
        assert!(!dir.join("app_key").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_runtime_login_gets_its_own_password_and_url() {
        let password = random32().unwrap();
        let files = missing_runtime(|_| false, &password, &DB).unwrap();
        let hex = hex(&password);
        assert_eq!(
            files,
            vec![
                SecretFile {
                    name: "runtime_database_url",
                    content: format!("postgres://ulb_app:{hex}@db:5432/ulb")
                },
                SecretFile {
                    name: "runtime_db_password",
                    content: hex
                },
            ]
        );
        assert_eq!(runtime_login(&DB), "ulb_app");
        assert_eq!(missing_runtime(|_| true, &password, &DB), Some(Vec::new()));
        assert_eq!(
            missing_runtime(|name| name == "runtime_db_password", &password, &DB),
            None
        );
        assert_eq!(
            missing_runtime(|name| name == "runtime_database_url", &password, &DB),
            None
        );
    }

    #[test]
    fn an_existing_installation_gets_only_the_runtime_files() {
        // Installed before #147: key and owner pair exist, the runtime pair is added.
        let dir = fresh_dir("upgrade");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["app_key", "database_url", "db_password"] {
            std::fs::write(dir.join(name), "kept").unwrap();
        }
        let written = write_missing(&dir, random32, &DB, None).unwrap();
        assert_eq!(
            written,
            vec![
                "runtime_database_url",
                "runtime_db_password",
                "live_app_key",
                "live_app_secret",
                "redis_password"
            ]
        );
        assert_eq!(std::fs::read_to_string(dir.join("db_password")).unwrap(), "kept");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_live_server_gets_its_key_secret_and_redis_password() {
        let (key, secret, password) = (random32().unwrap(), random32().unwrap(), random32().unwrap());
        let files = missing_live(|_| false, [&key, &secret, &password]);
        let names: Vec<&str> = files.iter().map(|file| file.name).collect();
        assert_eq!(names, ["live_app_key", "live_app_secret", "redis_password"]);
        assert_eq!(files[0].content, hex(&key[..16]), "the public key is half as long");
        assert_eq!(files[1].content, hex(&secret));
        assert_eq!(files[2].content, hex(&password));
        // Each stands alone: only the missing one is written.
        let only = missing_live(|name| name != "redis_password", [&key, &secret, &password]);
        assert_eq!(
            only.iter().map(|file| file.name).collect::<Vec<_>>(),
            ["redis_password"]
        );
        assert_eq!(missing_live(|_| true, [&key, &secret, &password]), Vec::new());
    }

    #[test]
    fn write_missing_passes_a_random_failure_on() {
        let dir = fresh_dir("fail");
        let error = write_missing(&dir, || Err(std::io::Error::other("no entropy")), &DB, None).unwrap_err();
        assert_eq!(error.to_string(), "no entropy");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const DB: Database<'static> = Database {
        host: "db",
        name: "ulb",
    };

    #[test]
    fn base64_matches_the_rfc_vectors() {
        let vectors = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in vectors {
            assert_eq!(base64(plain.as_bytes()), encoded, "{plain}");
        }
        assert_eq!(base64(&[0xff, 0xef, 0x3e]), "/+8+");
    }

    #[test]
    fn hex_is_lower_case_and_two_digits_per_byte() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    }

    // Random inputs, not literals: the tests must not hold fixed key material
    // (CodeQL rust/hard-coded-cryptographic-value).
    fn two_random() -> ([u8; 32], [u8; 32]) {
        (random32().unwrap(), random32().unwrap())
    }

    #[test]
    fn fresh_directory_gets_every_file() {
        let (key, password) = two_random();
        let files = missing(|_| false, &key, &password, &DB).unwrap();
        let password = hex(&password);
        assert_eq!(password.len(), 64);
        assert_eq!(
            files,
            vec![
                SecretFile {
                    name: "app_key",
                    content: format!("base64:{}", base64(&key))
                },
                SecretFile {
                    name: "database_url",
                    content: format!("postgres://ulb:{password}@db:5432/ulb")
                },
                SecretFile {
                    name: "db_password",
                    content: password
                },
            ]
        );
    }

    #[test]
    fn existing_files_are_kept() {
        let (key, password) = two_random();
        assert_eq!(missing(|_| true, &key, &password, &DB), Some(vec![]));
        let only_key = missing(|name| name != "app_key", &key, &password, &DB).unwrap();
        assert_eq!(only_key.len(), 1);
        assert_eq!(only_key[0].name, "app_key");
    }

    #[test]
    fn half_a_database_secret_needs_a_person() {
        let (key, password) = two_random();
        assert_eq!(missing(|name| name == "db_password", &key, &password, &DB), None);
        assert_eq!(missing(|name| name == "database_url", &key, &password, &DB), None);
    }
}
