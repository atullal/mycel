//! User-initiated handover from the old signed host. Only a completion flag
//! crosses IPC. File selection, consent and the recovery key stay in native UI.
use std::io::{self, Read, Write};

use mycel_node::recovery::ActiveProfile;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath, MessageDialogButtons};
use tauri_plugin_fs::{FsExt, OpenOptions};

use crate::Rt;

fn write_document(
    app: &AppHandle,
    target: FilePath,
    profile: &std::path::Path,
    input: &mut impl Read,
) -> io::Result<()> {
    // A desktop picker can navigate into app data. Backups and plaintext
    // recovery keys must never be included in a future backup of that profile.
    #[cfg(desktop)]
    if let Ok(path) = target.clone().into_path() {
        let parent = path.parent().ok_or_else(|| io::Error::other("Choose a document outside Mycel."))?;
        if parent.canonicalize()?.starts_with(profile.canonicalize()?) {
            return Err(io::Error::other("Choose a document outside the Mycel profile."));
        }
        if path.is_symlink() {
            return Err(io::Error::other("Choose a new document instead of a symbolic link."));
        }
    }
    #[cfg(mobile)]
    let _ = profile;
    // Read/write avoids Android's truncating "w" provider mode. Refuse to
    // replace a previous backup even if a picker returned an existing file.
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true);
    let result = (|| {
        let mut out = app.fs().open(target.clone(), options)?;
        let metadata = out.metadata()?;
        if metadata.len() != 0 {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Choose a new, empty file."));
        }
        #[cfg(all(unix, desktop))]
        {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        let copied = io::copy(input, &mut out).and_then(|_| out.flush()).and_then(|_| {
            // A document provider may return a pipe. It commits on close.
            if metadata.is_file() { out.sync_all() } else { Ok(()) }
        });
        if copied.is_err() {
            // The destination was empty when selected. Restore it on an interrupted copy.
            let _ = out.set_len(0);
        }
        copied
    })();
    #[cfg(target_os = "ios")]
    let _ = app.fs().stop_accessing_security_scoped_resource(target);
    result
}

fn handover(app: AppHandle, rt: Rt) -> Result<bool, String> {
    let err = |e: io::Error| e.to_string();
    let profiles = ActiveProfile::open(rt.data_dir()).map_err(|e| e.to_string())?;
    if !app.dialog().message("Export this Mycel identity, conversations and available attachments? Anyone with the backup and the separate recovery key can use this identity.")
        .title("Transfer to native Mycel").buttons(MessageDialogButtons::OkCancelCustom("Continue".into(), "Cancel".into()))
        .blocking_show() {
        return Ok(false);
    }
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&cache).map_err(err)?;
    let stage = tempfile::tempdir_in(cache).map_err(err)?;
    // The iOS picker reserves a file in Documents with the suggested name.
    // A unique name prevents a previous document being offered by that picker.
    let suffix = stage.path().file_name().and_then(|name| name.to_str()).unwrap_or("transfer").trim_start_matches('.');
    let filename = format!("Mycel-{suffix}.mycelbackup");
    let key_name = format!("Mycel recovery key-{suffix}.txt");
    let path = stage.path().join(&filename);
    let Some(target) =
        app.dialog().file().set_title("Save encrypted Mycel backup").set_file_name(&filename).blocking_save_file()
    else {
        return Ok(false);
    };
    let key = profiles.export_backup(&rt, &path).map_err(|e| e.to_string())?;
    write_document(&app, target, rt.data_dir(), &mut std::fs::File::open(&path).map_err(err)?).map_err(err)?;
    drop(stage);

    loop {
        let save_key = app
            .dialog()
            .message(format!(
                "Keep this key separately from the backup. You will need both to restore in native Mycel.\n\n{key}"
            ))
            .title("Your Mycel recovery key")
            .buttons(MessageDialogButtons::OkCancelCustom("Save key separately…".into(), "I recorded the key".into()))
            .blocking_show();
        if !save_key {
            break;
        }
        let Some(destination) =
            app.dialog().file().set_title("Save recovery key separately").set_file_name(&key_name).blocking_save_file()
        else {
            continue;
        };
        match write_document(&app, destination, rt.data_dir(), &mut key.as_bytes()) {
            Ok(()) => break,
            Err(e) => {
                app.dialog().message(e.to_string()).title("Could not save recovery key").blocking_show();
            }
        }
    }
    Ok(true)
}

#[tauri::command]
pub async fn export_native_handover(app: AppHandle, rt: State<'_, Rt>) -> Result<bool, String> {
    let runtime = rt.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handover(app, runtime)).await.map_err(|e| e.to_string())?
}
