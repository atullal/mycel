//! An Android process owns one node across Activity recreation.
use super::*;
use jni::errors::{Error as JniError, Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::refs::Global;
use jni::sys::{jboolean, jbyteArray, jint, jlong, jstring};
use jni::{Env, EnvUnowned, JavaVM, jni_sig, jni_str};
use std::sync::{Arc, OnceLock, RwLock};

// Keep the class loaded by the app's ClassLoader and only its application
// context. Local references and Env are never carried across callbacks.
struct Vault {
    vm: JavaVM,
    class: Global<JClass<'static>>,
    context: Global<JObject<'static>>,
}
static VAULT: OnceLock<Vault> = OnceLock::new();

// The node can be closed and opened again inside the process, so a network-mode
// change applies without the app quitting. Calls hold their own reference, so
// a close waits for nothing and never frees a node that is still in use.
static NODE: RwLock<Option<Arc<NativeNode>>> = RwLock::new(None);

fn node() -> Option<Arc<NativeNode>> {
    NODE.read().expect("node lock").clone()
}

fn install_vault(env: &mut Env<'_>, context: JObject<'_>) -> Result<()> {
    if VAULT.get().is_none() {
        anyhow::ensure!(!context.is_null(), "Application context is unavailable");
        let class = env.find_class(jni_str!("com/atullal/mycel/nativeapp/DeviceVault"))?;
        let vault =
            Vault { vm: env.get_java_vm()?, class: env.new_global_ref(class)?, context: env.new_global_ref(context)? };
        VAULT.get_or_init(|| {
            // SAFETY: The standalone app owns the NDK context. Both handles are
            // retained in VAULT for the VM's lifetime, including across restarts.
            unsafe {
                ndk_context::initialize_android_context(vault.vm.get_raw().cast(), vault.context.as_raw().cast())
            };
            vault
        });
    }
    mycel_node::install_android_vault(read_seed, add_seed);
    Ok(())
}

fn with_vault<T>(work: impl FnOnce(&mut Env<'_>, &JClass<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
    let vault = VAULT.get().ok_or_else(|| anyhow!("Device key store is not open"))?;
    // Creates a local frame even when called from an already attached Java thread.
    vault.vm.attach_current_thread_for_scope(|env| {
        let result = work(env, &vault.class, &vault.context);
        check_vault_exception(env)?;
        result
    })
}

// A locked or damaged vault is an error, never an absent identity. Do not
// return Java exception details (which may contain paths) in the JSON reply.
fn check_vault_exception(env: &Env<'_>) -> Result<()> {
    if env.exception_check() {
        env.exception_clear();
        return Err(anyhow!("Android Keystore could not access the device identity"));
    }
    Ok(())
}

fn read_seed(account: &str) -> Result<Option<[u8; 32]>> {
    with_vault(|env, class, context| {
        let account = env.new_string(account)?;
        let value = env
            .call_static_method(
                class,
                jni_str!("read"),
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)[B"),
                &[context.into(), (&account).into()],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let value = JByteArray::cast_local(env, value)?;
        let bytes = mycel_crypto::Zeroizing::new(env.convert_byte_array(&value)?);
        value.set_region(env, 0, &vec![0; bytes.len()])?;
        let seed: [u8; 32] = bytes.as_slice().try_into().map_err(|_| anyhow!("Invalid device seed length"))?;
        Ok(Some(seed))
    })
}

fn add_seed(account: &str, seed: [u8; 32]) -> Result<()> {
    let secret = mycel_crypto::Zeroizing::new(seed);
    with_vault(|env, class, context| {
        let account = env.new_string(account)?;
        let bytes = env.byte_array_from_slice(secret.as_slice())?;
        let written = env.call_static_method(
            class,
            jni_str!("add"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;[B)V"),
            &[context.into(), (&account).into(), (&bytes).into()],
        );
        // Clear a pending exception before calling JNI to wipe the temporary
        // Java byte array, including on a failed write.
        let status = check_vault_exception(env);
        bytes.set_region(env, 0, &[0; 32])?;
        status?;
        written?;
        Ok(())
    })
}

// Scope each call to the Java caller's frame. Preserve pending Java
// exceptions and convert JNI failures or Rust panics at the FFI boundary.
fn native<'local, T: Default>(mut env: EnvUnowned<'local>, work: impl FnOnce(&mut Env<'local>) -> JniResult<T>) -> T {
    env.with_env(work).resolve::<ThrowRuntimeExAndDefault>()
}

fn reply<'local>(env: EnvUnowned<'local>, work: impl FnOnce(&mut Env<'local>) -> Result<Value>) -> jstring {
    native(env, |env| {
        let result = work(env);
        if env.exception_check() {
            return Err(JniError::JavaException);
        }
        let json = match result {
            Ok(value) => json!({"value": value}),
            Err(error) => json!({"error": format!("{error:#}")}),
        };
        Ok(env.new_string(json.to_string())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_open(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    path: JString<'_>,
    context: JObject<'_>,
) -> jstring {
    open_node(env, path, context, None)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_openWithMode(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    path: JString<'_>,
    context: JObject<'_>,
    mode: JString<'_>,
) -> jstring {
    open_node(env, path, context, Some(mode))
}

fn open_node(env: EnvUnowned<'_>, path: JString<'_>, context: JObject<'_>, mode: Option<JString<'_>>) -> jstring {
    reply(env, |env| {
        install_vault(env, context)?;
        let mut slot = NODE.write().expect("node lock");
        if slot.is_none() {
            let path = PathBuf::from(path.try_to_string(env)?);
            let handle = if let Some(mode) = mode {
                NativeNode::open_with_mode(path, &mode.try_to_string(env)?)?
            } else {
                NativeNode::open(path, NetworkMode::Internet)?
            };
            *slot = Some(Arc::new(handle));
        } else if mode.is_some() {
            return Err(anyhow!("Mycel is already running"));
        }
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_call(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    command: JString<'_>,
    args: JString<'_>,
) -> jstring {
    reply(env, |env| {
        let command = command.try_to_string(env)?;
        let args = args.try_to_string(env)?;
        node().ok_or_else(|| anyhow!("Mycel is closed"))?.invoke(&command, serde_json::from_str(&args)?)
    })
}

/// Stops the node's connections and releases it. `open` starts it again and
/// reads the saved network mode, so this is how a mode change takes effect.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_close(env: EnvUnowned<'_>, _: JClass<'_>) -> jstring {
    reply(env, |_| {
        let taken = NODE.write().expect("node lock").take();
        if let Some(node) = taken {
            node.executor.block_on(node.node.shutdown())?;
            // Calls still running keep their reference until they finish.
        }
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_revision(env: EnvUnowned<'_>, _: JClass<'_>) -> jlong {
    native(env, |_| Ok(node().map_or(0, |n| n.revision.load(Ordering::Relaxed) as jlong)))
}

fn packet(env: &mut Env<'_>, bytes: Option<Vec<u8>>) -> JniResult<jbyteArray> {
    match bytes {
        Some(data) => Ok(env.byte_array_from_slice(&data)?.into_raw()),
        None => Ok(ptr::null_mut()),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_videoNext(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    call: JString<'_>,
) -> jbyteArray {
    native(env, |env| {
        let call = call.try_to_string(env)?;
        packet(env, node().and_then(|n| n.next_frame(&call)))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_videoPush(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    call: JString<'_>,
    frame: JByteArray<'_>,
    number: jlong,
) -> jboolean {
    native(env, |env| {
        if frame.is_null() || number < 0 || !(1..=video::MAX_PACKET).contains(&frame.len(env)?) {
            return Ok(false);
        }
        let call = call.try_to_string(env)?;
        let bytes = env.convert_byte_array(frame)?;
        Ok(node().is_some_and(|n| n.push_frame(&call, &bytes, number as u64)))
    })
}

// BLE events share the native link's short control queue. Packet bytes never
// pass through strings or JSON, and background Java threads do their own I/O.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleInfo(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    psm: jint,
) -> jbyteArray {
    native(env, |env| {
        let value = u16::try_from(psm).ok().and_then(|psm| mycel_link_ble::android::active()?.info(psm));
        packet(env, value)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleEvent(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    event: JString<'_>,
    peripheral: JString<'_>,
    channel: jlong,
    value: JByteArray<'_>,
) -> jboolean {
    native(env, |env| {
        let Some(driver) = mycel_link_ble::android::active() else { return Ok(false) };
        if channel < 0 || event.is_null() {
            return Ok(false);
        }
        let event = event.try_to_string(env)?;
        if event.len() > 24 {
            return Ok(false);
        }
        let pid = if peripheral.is_null() {
            None
        } else {
            let p = peripheral.try_to_string(env)?;
            if p.is_empty() || p.len() > 72 {
                return Ok(false);
            }
            Some(p)
        };
        let bytes = if value.is_null() {
            Vec::new()
        } else {
            if value.len(env)? > 99 {
                return Ok(false);
            }
            env.convert_byte_array(value)?
        };
        Ok(driver.event(&event, pid.as_deref(), channel as u64, &bytes))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_blePoll(env: EnvUnowned<'_>, _: JClass<'_>) -> jstring {
    native(env, |env| match mycel_link_ble::android::active().and_then(|d| d.poll()) {
        Some(value) => Ok(env.new_string(value)?.into_raw()),
        None => Ok(ptr::null_mut()),
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleRx(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    channel: jlong,
    bytes: JByteArray<'_>,
) -> jboolean {
    native(env, |env| {
        if channel <= 0 || bytes.is_null() || !(1..=mycel_link_ble::android::MAX_RX).contains(&bytes.len(env)?) {
            return Ok(false);
        }
        let Some(driver) = mycel_link_ble::android::active() else { return Ok(false) };
        let data = env.convert_byte_array(bytes)?;
        Ok(driver.rx(channel as u64, &data))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleTx(
    env: EnvUnowned<'_>,
    _: JClass<'_>,
    channel: jlong,
) -> jbyteArray {
    native(env, |env| {
        if channel <= 0 {
            return Ok(ptr::null_mut());
        }
        packet(env, mycel_link_ble::android::active().and_then(|d| d.tx(channel as u64)))
    })
}
