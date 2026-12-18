//! Portable, explicitly user-created device backups. The authenticated stream
//! contains a device seed and a stored ZIP, all encrypted under a fresh random
//! recovery key. Restoring stages an independent profile before switching.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, ensure};
use data_encoding::BASE32_NOPAD;
use mycel_crypto::{DeviceKeys, SymKey, open_stream, random, seal_stream};
use tempfile::{NamedTempFile, tempfile_in};
use zeroize::Zeroizing;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{Runtime, StoredContact};
use crate::identity::{self, ProfileLock};
use crate::store::DbStore;
use mycel_crypto::SignPk;
use mycel_sync::Replica;
use mycel_trust::SpaceId;

const MAGIC: &[u8] = b"MYCEL-DEVICE-BACKUP-1\0";
const AAD: &[u8] = b"mycel/v1/portable-device-backup";
const POINTER: &str = "active-recovered-profile";
const MAX_FILES: usize = 1_000_000;

pub struct ActiveProfile {
    base: PathBuf,
    _session: ProfileLock,
}

impl ActiveProfile {
    pub fn open(base: &Path) -> Result<Self> {
        fs::create_dir_all(base)?;
        ensure!(fs::symlink_metadata(base)?.is_dir(), "invalid profile directory");
        let base = base.canonicalize()?;
        let session = ProfileLock::acquire(&base.join(".native-session"))?;
        Ok(Self { base, _session: session })
    }

    /// Erases every Mycel profile kept under `base`: the original profile,
    /// restored ones and the pointer between them, then this app's device
    /// identities in the platform secret store. Refuses, changing nothing,
    /// while the native session or any of those profiles is open. Exported
    /// backups, other devices and copies held by other people are untouched.
    /// Files go first, so an interrupted erase can be repeated and never
    /// leaves a profile whose key has gone.
    pub fn erase_device(base: &Path) -> Result<()> {
        let session = Self::open(base)?;
        let mut leases = Vec::new();
        let mut doomed = Vec::new();
        leases.push(ProfileLock::lock_existing(&session.base)?);
        for entry in fs::read_dir(&session.base)? {
            let entry = entry?;
            let name = entry.file_name();
            // Unlinking a held lock file would defeat the lease (identity.rs).
            if name == ".native-session" || name == identity::LOCK {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() && name.to_string_lossy().starts_with("restored-") {
                leases.push(ProfileLock::lock_existing(&entry.path())?);
            }
            doomed.push((entry.path(), kind.is_dir()));
        }
        for (path, directory) in doomed {
            if directory { fs::remove_dir_all(&path) } else { fs::remove_file(&path) }
                .with_context(|| format!("erase {}", path.display()))?;
        }
        identity::sync_dir(&session.base)?;
        drop(leases);
        identity::erase_device_secrets()
    }

    pub fn path(&self) -> Result<PathBuf> {
        let Some(id) = identity::read_optional(&self.base.join(POINTER), 32)? else {
            return Ok(self.base.clone());
        };
        ensure!(id.len() == 32 && id.iter().all(|b| b.is_ascii_hexdigit()), "invalid active profile reference");
        let path = self.base.join(format!("restored-{}", std::str::from_utf8(&id)?));
        ensure!(fs::symlink_metadata(&path)?.is_dir(), "restored profile is unavailable");
        Ok(path)
    }

    pub fn export_backup(&self, runtime: &Runtime, destination: &Path) -> Result<String> {
        let dir = destination.parent().context("choose a backup file")?.canonicalize()?;
        ensure!(!dir.starts_with(&self.base), "choose a backup destination outside Mycel's profile");
        // Save panels may reserve an empty output file. Never replace an existing nonempty backup.
        let reserved = match fs::symlink_metadata(destination) {
            Ok(m) => {
                ensure!(m.is_file() && m.len() == 0, "choose a new backup file");
                true
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };

        let mut archive = tempfile_in(runtime.data_dir())?;
        let mut zip = ZipWriter::new(&mut archive);
        // The snapshot is a database of its own, closed before it is read back.
        let snapshot = tempfile::tempdir_in(runtime.data_dir())?;
        let database = snapshot.path().join("mycel.redb");
        runtime.store.snapshot_to(&database)?;
        zip.start_file("mycel.redb", entry_options())?;
        io::copy(&mut File::open(&database)?, &mut zip)?;
        drop(snapshot);

        if let Some(chunks) = runtime.node.chunk_store() {
            chunks.save()?;
        }
        visit_assets(runtime.data_dir(), |name, file| {
            zip.start_file(name, entry_options())?;
            Ok(io::copy(file, &mut zip)?)
        })?;
        zip.finish()?;
        archive.rewind()?;

        let mut prefix = Zeroizing::new([0u8; 64]);
        prefix[..32].copy_from_slice(&runtime.keys.seed());
        prefix[32..].copy_from_slice(&runtime.keys.sign_pk().0);
        let key = SymKey::generate();
        let nonce = random();
        let mut output = NamedTempFile::new_in(&dir)?;
        output.write_all(MAGIC)?;
        output.write_all(&nonce)?;
        seal_stream(&key, &nonce, AAD, &mut Cursor::new(&prefix[..]).chain(archive), output.as_file_mut(), |_| {})?;
        output.as_file().sync_all()?;
        if reserved {
            let meta = fs::symlink_metadata(destination)?;
            ensure!(meta.is_file() && meta.len() == 0, "backup destination changed");
            output.persist(destination)?;
        } else {
            output.persist_noclobber(destination)?;
        }
        identity::sync_dir(&dir)?;
        Ok(format!("MB1-{}", BASE32_NOPAD.encode(&key.0)))
    }

    /// Publish a new active-profile pointer only after complete authentication,
    /// extraction, database verification and platform-specific key provisioning.
    pub fn restore_backup(&self, source: &Path, recovery_key: &str) -> Result<()> {
        let key = decode_key(recovery_key)?;
        let mut input = open_regular(source)?;
        let mut header = vec![0; MAGIC.len()];
        input.read_exact(&mut header)?;
        ensure!(header == MAGIC, "unsupported Mycel backup format");
        let mut stored_nonce = Vec::with_capacity(24);
        Read::by_ref(&mut input).take(24).read_to_end(&mut stored_nonce)?;
        let nonce: [u8; 24] = stored_nonce.try_into().map_err(|_| anyhow!("backup nonce is incomplete"))?;

        let mut zip_file = tempfile_in(&self.base)?;
        let mut output = BackupReader { identity: Zeroizing::new(Vec::with_capacity(64)), archive: &mut zip_file };
        open_stream(&key, &nonce, AAD, &mut input, &mut output, |_| {})
            .map_err(|_| anyhow!("Could not read this backup. Check the recovery key and file."))?;
        ensure!(output.identity.len() == 64, "backup identity is incomplete");
        let seed = Zeroizing::new(<[u8; 32]>::try_from(&output.identity[..32])?);
        let expected = DeviceKeys::from_seed(*seed).sign_pk();
        ensure!(expected.0 == output.identity[32..], "backup identity mismatch");
        drop(output);
        zip_file.rewind()?;
        let staging = tempfile::Builder::new().prefix(".restoring-").tempdir_in(&self.base)?;
        unpack(zip_file, staging.path())?;
        self.activate_staged(staging, &seed)
    }

    /// Import an existing, offline Tauri profile without ever opening its runtime.
    pub fn import_legacy_profile(&self, source: &Path) -> Result<()> {
        ensure!(fs::symlink_metadata(source)?.is_dir(), "select the older Mycel profile folder");
        let source = source.canonicalize()?;
        ensure!(
            !source.starts_with(&self.base) && !self.base.starts_with(&source),
            "select a separate legacy profile folder"
        );
        let _lease =
            ProfileLock::lock_existing(&source).context("quit the older Mycel before importing its profile")?;
        let db_path = source.join("mycel.redb");
        let mut input = open_regular(&db_path).context("the folder does not contain a Mycel database")?;
        // redb's read-only handle rejects an active writer and holds that lock for the complete snapshot.
        let _database = redb::ReadOnlyDatabase::open(&db_path)
            .context("quit the older Mycel first and select a cleanly closed profile")?;
        let keys = identity::read_legacy_identity(&source)?;
        let staging = tempfile::Builder::new().prefix(".importing-").tempdir_in(&self.base)?;
        copy_private(&mut input, &staging.path().join("mycel.redb"))?;
        visit_assets(&source, |name, file| copy_private(file, &staging.path().join(name)))?;
        self.activate_staged(staging, &Zeroizing::new(keys.seed()))
    }

    fn activate_staged(&self, staging: tempfile::TempDir, seed: &[u8; 32]) -> Result<()> {
        let keys = Arc::new(DeviceKeys::from_seed(*seed));
        let expected = keys.sign_pk();
        let db_path = staging.path().join("mycel.redb");
        ensure!(fs::metadata(&db_path)?.len() > 0, "backup database is missing");
        DbStore::validate_snapshot(&db_path)?;
        let current = self.path()?;
        validate_history(&db_path, keys)?;
        let mode_path = staging.path().join("network-mode");
        if let Some(bytes) = identity::read_optional(&mode_path, 64)? {
            ensure!(
                matches!(std::str::from_utf8(&bytes)?.trim(), "lan" | "internet" | "local"),
                "invalid backup network mode"
            );
        }
        // Restoring identity and history must not expand local network permissions.
        // Keep the more restrictive mode and this device's own donation choices.
        if !matches!(Runtime::saved_network_mode(&current), Ok(None | Some(crate::api::NetworkMode::Internet))) {
            identity::atomic_write(&mode_path, b"lan", true)?;
        }
        super::resources::retain_device_choices(&current, staging.path())?;
        identity::atomic_write(&staging.path().join("identity.key"), &seed[..], false)?;
        {
            let lease = ProfileLock::acquire(staging.path())?;
            let restored = identity::load(staging.path(), &lease)?;
            ensure!(restored.keys.sign_pk() == expected && restored.replaced.is_none(), "restored identity mismatch");
        }
        sync_directories(staging.path())?;
        let id = hex::encode(random::<16>());
        let final_path = self.base.join(format!("restored-{id}"));
        ensure!(!final_path.try_exists()?, "recovery directory already exists");
        fs::rename(staging.path(), &final_path)?;
        let _ = staging.keep();
        identity::sync_dir(&self.base)?;
        identity::atomic_write(&self.base.join(POINTER), id.as_bytes(), true)
    }
}

fn decode_key(raw: &str) -> Result<SymKey> {
    let code = Zeroizing::new(raw.trim().to_ascii_uppercase());
    let body = code.strip_prefix("MB1-").context("invalid Mycel recovery key")?;
    let bytes = Zeroizing::new(BASE32_NOPAD.decode(body.as_bytes()).context("invalid Mycel recovery key")?);
    Ok(SymKey(bytes.as_slice().try_into().context("invalid Mycel recovery key")?))
}

fn open_regular(path: &Path) -> Result<File> {
    ensure!(fs::symlink_metadata(path)?.is_file(), "backup input is not a regular file");
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    ensure!(file.metadata()?.is_file(), "backup input changed");
    Ok(file)
}

fn entry_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true).unix_permissions(0o600)
}

fn visit_assets(base: &Path, mut copy: impl FnMut(&str, &mut File) -> Result<u64>) -> Result<()> {
    let mut count = 1;
    for name in ["files", "blobs", "network-mode"] {
        match fs::symlink_metadata(base.join(name)) {
            Ok(_) => visit_path(base, Path::new(name), &mut count, &mut copy)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn visit_path(
    base: &Path,
    relative: &Path,
    count: &mut usize,
    copy: &mut impl FnMut(&str, &mut File) -> Result<u64>,
) -> Result<()> {
    let path = base.join(relative);
    let meta = fs::symlink_metadata(&path)?;
    if meta.is_dir() {
        ensure!(relative.components().count() < 16, "attachment directory is nested too deeply");
        for entry in fs::read_dir(&path)? {
            let name = entry?.file_name();
            let text = name.to_str().context("attachment has a nonportable filename")?;
            // On old Android installations files/ also holds the platform's files.
            if relative == Path::new("files") && !(text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())) {
                continue;
            }
            if text.starts_with('.') && text != ".chunks" && !relative.starts_with("files") {
                continue;
            }
            visit_path(base, &relative.join(name), count, copy)?;
        }
    } else {
        let mut file = open_regular(&path)?;
        let name = relative.to_str().context("invalid attachment path")?.replace(std::path::MAIN_SEPARATOR, "/");
        safe_name(&name)?;
        *count += 1;
        ensure!(*count <= MAX_FILES, "profile has too many files");
        ensure!(copy(&name, &mut file)? == meta.len(), "profile file changed; try again");
    }
    Ok(())
}

fn copy_private(input: &mut File, dest: &Path) -> Result<u64> {
    fs::create_dir_all(dest.parent().context("missing profile directory")?)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut output = options.open(dest)?;
    let bytes = io::copy(input, &mut output)?;
    ensure!(bytes == input.metadata()?.len(), "incomplete profile file");
    output.sync_all()?;
    Ok(bytes)
}

fn validate_history(path: &Path, keys: Arc<DeviceKeys>) -> Result<()> {
    let store = DbStore::open(path)?;
    super::keeper::KeeperPlan::load(&store)?;
    store.kv_decode::<Vec<StoredContact>>("contacts")?;
    store.kv_decode::<Vec<(SignPk, String)>>("contacts-awaiting")?;
    store.kv_decode::<Vec<(SpaceId, SignPk)>>("requests")?;
    super::load_set::<SignPk>(&store, "blocked")?;
    super::load_set::<SpaceId>(&store, "hidden")?;
    super::load_set::<(SpaceId, mycel_crypto::Hash32)>(&store, "hidden_messages")?;
    let (spaces, unreadable) = store.load_spaces()?;
    ensure!(unreadable == 0, "profile contains unreadable conversation records");
    for (space, (mut ops, envs)) in spaces {
        let index = ops.iter().position(|op| op.id() == space).context("conversation is missing its origin")?;
        let n_ops = ops.len();
        let n_envs = envs.len();
        let genesis = ops.swap_remove(index);
        let secrets = store.space_secrets(&space)?;
        if let Some(sealed) = &secrets {
            ensure!(
                Replica::can_restore_secrets(&keys, &space, sealed),
                "could not open conversation keys with this identity"
            );
        }
        let replica = Replica::restore_with_secrets(keys.clone(), genesis, ops, envs, secrets.as_deref(), None)?;
        ensure!(
            replica.op_ids().len() == n_ops && replica.envelope_ids().len() == n_envs,
            "some conversation records could not be recovered"
        );
    }
    store.close()
}

struct BackupReader<'a> {
    // The identity prefix never goes into the temporary ZIP.
    identity: Zeroizing<Vec<u8>>,
    archive: &'a mut File,
}
impl Write for BackupReader<'_> {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        let take = (64 - self.identity.len()).min(input.len());
        self.identity.extend_from_slice(&input[..take]);
        self.archive.write_all(&input[take..])?;
        Ok(input.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.archive.flush()
    }
}

fn safe_name(raw: &str) -> Result<&Path> {
    ensure!(
        raw.len() <= 4096
            && !raw.contains(['\\', ':', '\0'])
            && raw.split('/').all(|c| !c.is_empty() && c != "." && c != ".."),
        "invalid backup path"
    );
    let path = Path::new(raw);
    ensure!(
        path.components().count() <= 16 && path.components().all(|c| matches!(c, Component::Normal(_))),
        "invalid backup path"
    );
    ensure!(
        matches!(raw, "mycel.redb" | "network-mode") || raw.starts_with("files/") || raw.starts_with("blobs/"),
        "unexpected file in backup"
    );
    Ok(path)
}

fn unpack(zip_file: File, target: &Path) -> Result<()> {
    let archive_bytes = zip_file.metadata()?.len();
    let mut zip = ZipArchive::new(zip_file)?;
    ensure!(zip.len() <= MAX_FILES, "backup has too many entries");
    let mut remaining = archive_bytes;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        ensure!(
            entry.compression() == CompressionMethod::Stored && entry.size() == entry.compressed_size(),
            "unsupported backup compression"
        );
        ensure!(!entry.is_dir() && !entry.is_symlink(), "unexpected link or directory in backup");
        remaining = remaining.checked_sub(entry.size()).context("invalid backup sizes")?;
        let path = target.join(safe_name(&entry.name()?)?);
        fs::create_dir_all(path.parent().context("missing backup directory")?)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        let expected = entry.size();
        ensure!(io::copy(&mut entry, &mut file)? == expected, "incomplete backup file");
        file.sync_all()?;
    }
    Ok(())
}

fn sync_directories(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_directories(&entry.path())?;
        }
    }
    identity::sync_dir(dir)
}
