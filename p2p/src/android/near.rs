//! A classe `com.bindnet.node.core.direct.NativeNear`: o canal por UDP ao lado do TCP, na mesma rede.
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::os::fd::FromRawFd;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass};
use jni::sys::{jboolean, jbyteArray, jint, jlong};
use socket2::Socket;

use crate::home;
use crate::near::phone::Phone;
use crate::path::socket::mark;

static PHONES: LazyLock<Mutex<HashMap<jlong, Arc<Phone>>>> = LazyLock::new(Mutex::default);
static NEXT: AtomicI64 = AtomicI64::new(1);
const MAX: usize = 32;

fn phone(handle: jlong) -> Option<Arc<Phone>> {
    PHONES.lock().unwrap().get(&handle).cloned()
}

fn millis(time: jint) -> Duration {
    Duration::from_millis(time.max(0) as u64)
}

fn give(env: &JNIEnv, data: &[u8]) -> jbyteArray {
    env.byte_array_from_slice(data).map_or(std::ptr::null_mut(), |array| array.into_raw())
}

/// O socket passa a ser desta biblioteca, mesmo que falhe. 0 = não há canal.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_open(_: JNIEnv, _: JClass, socket: jint, patience: jint) -> jlong {
    if socket < 0 {
        return 0;
    }
    // SAFETY: o app soltou este descritor (detachFd) e não volta a usá-lo.
    let socket = unsafe { Socket::from_raw_fd(socket) };
    home::start();
    mark(&socket, true);
    let Ok(phone) = Phone::open(UdpSocket::from(socket), millis(patience)) else { return 0 };
    let mut phones = PHONES.lock().unwrap();
    if phones.len() >= MAX {
        return 0;
    }
    let handle = NEXT.fetch_add(1, Ordering::Relaxed);
    phones.insert(handle, Arc::new(phone));
    handle
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_offer(env: JNIEnv, _: JClass, handle: jlong) -> jbyteArray {
    phone(handle).map_or(std::ptr::null_mut(), |phone| give(&env, phone.offer()))
}

/// `host`: os 4 ou 16 bytes do endereço do canal TCP.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_connect(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    answer: JByteArray,
    host: JByteArray,
    rtt: jint,
) -> jboolean {
    let (Some(phone), Ok(answer), Ok(host)) = (phone(handle), env.convert_byte_array(&answer), env.convert_byte_array(&host)) else { return 0 };
    let ip = match (<[u8; 4]>::try_from(&host[..]), <[u8; 16]>::try_from(&host[..])) {
        (Ok(v4), _) => IpAddr::from(v4),
        (_, Ok(v6)) => IpAddr::from(v6),
        _ => return 0,
    };
    phone.connect(&answer, SocketAddr::new(ip, 0), millis(rtt)).into()
}

/// Espera parado enquanto a rede não acompanha; `false` = o canal acabou.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_send(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    kind: jint,
    data: JByteArray,
    heavy: jboolean,
) -> jboolean {
    let (Some(phone), Ok(data)) = (phone(handle), env.convert_byte_array(&data)) else { return 0 };
    phone.send((kind as u8, data), heavy != 0).into()
}

/// A moldura seguinte, com o tipo no primeiro byte; `null` = acabou.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_receive(env: JNIEnv, _: JClass, handle: jlong) -> jbyteArray {
    let Some((kind, mut data)) = phone(handle).and_then(|phone| phone.receive()) else { return std::ptr::null_mut() };
    data.insert(0, kind);
    give(&env, &data)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeNear_close(_: JNIEnv, _: JClass, handle: jlong) {
    let gone = PHONES.lock().unwrap().remove(&handle);
    if let Some(phone) = gone {
        phone.close();
    }
}
