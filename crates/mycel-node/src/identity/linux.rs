//! The signed-in desktop user's Secret Service. Opt-in keeps headless profiles usable.
use std::io::Write;
use std::process::{Command, Stdio};

use super::*;

const TOOL: &str = "/usr/bin/secret-tool";
pub(super) struct Keyring;

impl SecretStorage for Keyring {
    fn backend(&self) -> Backend {
        Backend::LinuxKeyring
    }

    fn read(&self, account: &str) -> Result<Option<[u8; 32]>> {
        let output = Command::new(TOOL)
            .args(["lookup", "application", "mycel-native", "account", account])
            .stdin(Stdio::null())
            .output()
            .context("Install libsecret-tools and unlock your desktop keyring")?;
        if !output.status.success() {
            if output.status.code() == Some(1) && output.stderr.is_empty() {
                return Ok(None);
            }
            bail!("The desktop keyring is unavailable or locked");
        }
        let raw = mycel_crypto::Zeroizing::new(output.stdout);
        let text = std::str::from_utf8(&raw).context("Invalid keyring item")?.trim();
        let mut seed = [0; 32];
        hex::decode_to_slice(text, &mut seed).context("Invalid keyring item")?;
        Ok(Some(seed))
    }

    fn add(&mut self, account: &str, seed: [u8; 32]) -> Result<()> {
        if let Some(saved) = self.read(account)? {
            anyhow::ensure!(saved == seed, "Keyring identity conflicts with this profile");
            return Ok(());
        }
        let mut child = Command::new(TOOL)
            .args(["store", "--label=Mycel device identity", "application", "mycel-native", "account", account])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Install libsecret-tools to use a desktop keyring")?;
        let secret = mycel_crypto::Zeroizing::new(hex::encode(seed));
        let result = child.stdin.take().context("Could not open the keyring input")?.write_all(secret.as_bytes());
        let status = child.wait()?;
        result?;
        anyhow::ensure!(status.success(), "Unlock your desktop keyring and try again");
        Ok(())
    }
}

pub fn enable_desktop_keyring(directory: &Path) -> Result<()> {
    anyhow::ensure!(Path::new(TOOL).is_file(), "Install libsecret-tools first");
    anyhow::ensure!(
        std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() || std::env::var_os("XDG_RUNTIME_DIR").is_some(),
        "Sign in to the desktop session first"
    );
    // Test the user's actual unlocked service before switching a live profile's launch mode.
    static SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _switch = SWITCH.lock().map_err(|_| anyhow::anyhow!("Key store is busy"))?;
    let mut vault = Keyring;
    let marker = DiskProfile(directory).read_marker()?.context("Open the profile first")?;
    let mut profile = DiskProfile(directory);
    let active = provision_keychain(&mut profile, &mut vault)?.context("Keyring identity unavailable")?;
    anyhow::ensure!(active.sign_pk().0 == marker.public_key, "Device identity changed");
    Ok(())
}
