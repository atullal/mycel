//! An Android process owns one node across Activity recreation.
use super::*;
use jni::JNIEnv;
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jlong, jstring};
use std::sync::{Arc, OnceLock, RwLock};

static CONTEXT: OnceLock<GlobalRef> = OnceLock::new();
// The node can be closed and opened again inside the process, so a network-mode
// change applies without the app quitting. Calls hold their own reference, so
// a close waits for nothing and never frees a node that is still in use.
static NODE: RwLock<Option<Arc<NativeNode>>> = RwLock::new(None);

fn node() -> Option<Arc<NativeNode>> {
    NODE.read().expect("node lock").clone()
}
static VAULT_CLASS: OnceLock<GlobalRef> = OnceLock::new();
static JAVA_VM: OnceLock<jni::JavaVM> = OnceLock::new();

fn with_vault<T>(work: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
    let vm = JAVA_VM.get().ok_or_else(|| anyhow!("Device key store is not open"))?;
    let class = VAULT_CLASS.get().ok_or_else(|| anyhow!("Device key store is not installed"))?;
    let context = CONTEXT.get().ok_or_else(|| anyhow!("Application context is unavailable"))?;
    let mut env = vm.attach_current_thread()?;
    env.with_local_frame(12, |env| {
        let result = work(env, class.as_obj().into(), context.as_obj());
        if env.exception_check()? {
            env.exception_clear()?;
            return Err(anyhow!("Android Keystore could not access the device identity"));
        }
        result
    })
}

fn read_seed(account: &str) -> Result<Option<[u8; 32]>> {
    with_vault(|env, class, context| {
        let account = env.new_string(account)?;
        let value = env
            .call_static_method(
                class,
                "read",
                "(Landroid/content/Context;Ljava/lang/String;)[B",
                &[JValue::Object(context), JValue::Object(account.as_ref())],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let value = JByteArray::from(value);
        let bytes = mycel_crypto::Zeroizing::new(env.convert_byte_array(&value)?);
        let seed: [u8; 32] = bytes.as_slice().try_into().map_err(|_| anyhow!("Invalid device seed length"))?;
        env.set_byte_array_region(&value, 0, &[0; 32])?;
        Ok(Some(seed))
    })
}

fn add_seed(account: &str, seed: [u8; 32]) -> Result<()> {
    let secret = mycel_crypto::Zeroizing::new(seed);
    with_vault(|env, class, context| {
        let account = env.new_string(account)?;
        let bytes = env.byte_array_from_slice(secret.as_slice())?;
        env.call_static_method(
            class,
            "add",
            "(Landroid/content/Context;Ljava/lang/String;[B)V",
            &[JValue::Object(context), JValue::Object(account.as_ref()), JValue::Object(bytes.as_ref())],
        )?;
        env.set_byte_array_region(&bytes, 0, &[0; 32])?;
        Ok(())
    })
}

fn reply(env: &mut JNIEnv<'_>, result: Result<Value>) -> jstring {
    let json = match result {
        Ok(value) => json!({"value": value}),
        Err(error) => json!({"error": format!("{error:#}")}),
    };
    env.new_string(json.to_string()).map(|s| s.into_raw()).unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_open(
    env: JNIEnv<'_>,
    _: JClass<'_>,
    path: JString<'_>,
    context: JObject<'_>,
) -> jstring {
    open_node(env, path, context, None)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_openWithMode(
    env: JNIEnv<'_>,
    _: JClass<'_>,
    path: JString<'_>,
    context: JObject<'_>,
    mode: JString<'_>,
) -> jstring {
    open_node(env, path, context, Some(mode))
}

fn open_node(mut env: JNIEnv<'_>, path: JString<'_>, context: JObject<'_>, mode: Option<JString<'_>>) -> jstring {
    let result = (|| {
        let vm = env.get_java_vm()?;
        let app = env.new_global_ref(context)?;
        CONTEXT.get_or_init(|| {
            // The standalone native app owns the NDK context for the lifetime of the VM.
            // Only the application Context is retained, never an Activity.
            unsafe {
                ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), app.as_obj().as_raw().cast())
            };
            app
        });
        if VAULT_CLASS.get().is_none() {
            let class = env.find_class("com/atullal/mycel/nativeapp/DeviceVault")?;
            let _ = VAULT_CLASS.set(env.new_global_ref(class)?);
        }
        JAVA_VM.get_or_init(|| vm);
        mycel_node::install_android_vault(read_seed, add_seed);
        let mut slot = NODE.write().expect("node lock");
        if slot.is_none() {
            let path: String = env.get_string(&path)?.into();
            let handle = if let Some(mode) = mode {
                let word: String = env.get_string(&mode)?.into();
                NativeNode::open_with_mode(PathBuf::from(path), &word)?
            } else {
                NativeNode::open(PathBuf::from(path), NetworkMode::Internet)?
            };
            *slot = Some(Arc::new(handle));
        } else if mode.is_some() {
            return Err(anyhow!("Mycel is already running"));
        }
        Ok(json!(true))
    })();
    reply(&mut env, result)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_call(
    mut env: JNIEnv<'_>,
    _: JClass<'_>,
    command: JString<'_>,
    args: JString<'_>,
) -> jstring {
    let result = (|| {
        let command: String = env.get_string(&command)?.into();
        let args: String = env.get_string(&args)?.into();
        node().ok_or_else(|| anyhow!("Mycel is closed"))?.invoke(&command, serde_json::from_str(&args)?)
    })();
    reply(&mut env, result)
}

/// Stops the node's connections and releases it. `open` starts it again and
/// reads the saved network mode, so this is how a mode change takes effect.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_close(mut env: JNIEnv<'_>, _: JClass<'_>) -> jstring {
    let taken = NODE.write().expect("node lock").take();
    let result = (|| {
        if let Some(node) = taken {
            node.executor.block_on(node.node.shutdown())?;
            // Calls still running keep their reference; the last one drops the node.
            drop(node);
        }
        Ok(json!(true))
    })();
    reply(&mut env, result)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_revision(_: JNIEnv<'_>, _: JClass<'_>) -> jlong {
    node().map_or(0, |n| n.revision.load(Ordering::Relaxed) as jlong)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_videoNext(
    mut env: JNIEnv<'_>,
    _: JClass<'_>,
    call: JString<'_>,
) -> jni::sys::jbyteArray {
    let Ok(call) = env.get_string(&call) else {
        return ptr::null_mut();
    };
    let Some(bytes) = node().and_then(|n| n.next_frame(&call.to_string_lossy())) else {
        return ptr::null_mut();
    };
    env.byte_array_from_slice(&bytes).map(|arr| arr.into_raw()).unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_videoPush(
    mut env: JNIEnv<'_>,
    _: JClass<'_>,
    call: JString<'_>,
    frame: jni::objects::JByteArray<'_>,
    number: jlong,
) -> jni::sys::jboolean {
    let Ok(len) = env.get_array_length(&frame) else {
        return 0;
    };
    if len <= 0 || len as usize > video::MAX_PACKET || number < 0 {
        return 0;
    }
    let Ok(call) = env.get_string(&call) else {
        return 0;
    };
    let Ok(bytes) = env.convert_byte_array(frame) else {
        return 0;
    };
    node().is_some_and(|n| n.push_frame(&call.to_string_lossy(), &bytes, number as u64)).into()
}

// BLE events share the native link's short control queue. Packet bytes never
// pass through strings or JSON, and background Java threads do their own I/O.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleInfo(
    env: JNIEnv<'_>,
    _: JClass<'_>,
    psm: jni::sys::jint,
) -> jni::sys::jbyteArray {
    let value = u16::try_from(psm).ok().and_then(|psm| mycel_link_ble::android::active()?.info(psm));
    value.and_then(|b| env.byte_array_from_slice(&b).ok()).map(|a| a.into_raw()).unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleEvent(
    mut env: JNIEnv<'_>,
    _: JClass<'_>,
    event: JString<'_>,
    peripheral: JString<'_>,
    channel: jlong,
    value: jni::objects::JByteArray<'_>,
) -> jni::sys::jboolean {
    let Some(driver) = mycel_link_ble::android::active() else { return 0 };
    if channel < 0 || event.is_null() {
        return 0;
    }
    let Ok(event) = env.get_string(&event).map(|s| s.to_string_lossy().into_owned()) else { return 0 };
    if event.len() > 24 {
        return 0;
    }
    let pid = if peripheral.is_null() {
        None
    } else {
        let Ok(p) = env.get_string(&peripheral).map(|s| s.to_string_lossy().into_owned()) else {
            return 0;
        };
        if p.is_empty() || p.len() > 72 {
            return 0;
        }
        Some(p)
    };
    let bytes = if value.is_null() {
        Vec::new()
    } else {
        let Ok(len) = env.get_array_length(&value) else {
            return 0;
        };
        if len > 99 {
            return 0;
        }
        let Ok(bytes) = env.convert_byte_array(value) else {
            return 0;
        };
        bytes
    };
    driver.event(&event, pid.as_deref(), channel as u64, &bytes) as _
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_blePoll(env: JNIEnv<'_>, _: JClass<'_>) -> jstring {
    mycel_link_ble::android::active()
        .and_then(|d| d.poll())
        .and_then(|s| env.new_string(s).ok())
        .map(|s| s.into_raw())
        .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleRx(
    env: JNIEnv<'_>,
    _: JClass<'_>,
    channel: jlong,
    bytes: jni::objects::JByteArray<'_>,
) -> jni::sys::jboolean {
    if channel <= 0 || bytes.is_null() {
        return 0;
    }
    let Ok(len) = env.get_array_length(&bytes) else { return 0 };
    if len <= 0 || len as usize > mycel_link_ble::android::MAX_RX {
        return 0;
    }
    let Some(driver) = mycel_link_ble::android::active() else { return 0 };
    let Ok(data) = env.convert_byte_array(bytes) else { return 0 };
    driver.rx(channel as u64, &data) as _
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_atullal_mycel_nativeapp_Core_bleTx(
    env: JNIEnv<'_>,
    _: JClass<'_>,
    channel: jlong,
) -> jni::sys::jbyteArray {
    if channel <= 0 {
        return ptr::null_mut();
    }
    mycel_link_ble::android::active()
        .and_then(|d| d.tx(channel as u64))
        .and_then(|b| env.byte_array_from_slice(&b).ok())
        .map(|a| a.into_raw())
        .unwrap_or(ptr::null_mut())
}
