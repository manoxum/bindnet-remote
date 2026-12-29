//! A classe `com.bindnet.node.core.direct.NativeDirect`. Cada canal é um número numa tabela, nunca um
//! ponteiro: usar um já fechado dá erro e mais nada.
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring};
use socket2::Socket;

use super::node::Node;
use crate::home;

static NODES: LazyLock<Mutex<HashMap<jlong, Arc<Node>>>> = LazyLock::new(Mutex::default);
static NEXT: AtomicI64 = AtomicI64::new(1);
/// Tentativas ao mesmo tempo; mais do que isto é o app a esquecer-se de fechar.
const MAX: usize = 32;
const MOST: usize = 64 << 10;

fn node(handle: jlong) -> Option<Arc<Node>> {
    NODES.lock().unwrap().get(&handle).cloned()
}

pub(super) fn fail<T: Default>(env: &mut JNIEnv, reason: &str) -> T {
    let _ = env.throw_new("java/io/IOException", reason);
    T::default()
}

pub(super) fn text(env: &mut JNIEnv, text: &JString) -> Option<String> {
    env.get_string(text).ok().map(Into::into)
}

/// `NativeDirect.protect` chamado do fio da rede, que não conhece as classes do app.
pub(super) fn protector(env: &mut JNIEnv, class: &JClass) -> Option<Box<dyn Fn(&Socket) -> bool + Send + Sync>> {
    let (vm, class) = (env.get_java_vm().ok()?, env.new_global_ref(class).ok()?);
    // Usa-se a classe que nos chamou.
    Some(Box::new(move |socket: &Socket| {
        use std::os::fd::AsRawFd;
        let Ok(mut env) = vm.attach_current_thread_as_daemon() else { return false };
        let class: &JClass = class.as_obj().into();
        let done = env.call_static_method(class, "protect", "(I)Z", &[JValue::Int(socket.as_raw_fd())]);
        if env.exception_check().unwrap_or(true) {
            let _ = env.exception_clear();
            return false;
        }
        done.and_then(|done| done.z()).unwrap_or(false)
    }))
}

fn open(env: &mut JNIEnv, class: &JClass, stun: &JString) -> Option<jlong> {
    home::start();
    let stun = text(env, stun)?;
    let protect = protector(env, class)?;
    let mut nodes = NODES.lock().unwrap();
    if nodes.len() >= MAX {
        return None;
    }
    let handle = NEXT.fetch_add(1, Ordering::Relaxed);
    nodes.insert(handle, Arc::new(Node::open(stun, Box::new(protect))?));
    Some(handle)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_open(mut env: JNIEnv, class: JClass, stun: JString) -> jlong {
    open(&mut env, &class, &stun).unwrap_or_else(|| fail(&mut env, "canal direto indisponível"))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_routes(mut env: JNIEnv, _: JClass, handle: jlong) -> jstring {
    let found = node(handle).and_then(|node| node.routes()).and_then(|routes| String::from_utf8(routes).ok());
    match found.and_then(|routes| env.new_string(routes).ok()) {
        Some(routes) => routes.into_raw(),
        None => {
            fail::<()>(&mut env, "sem endereços por onde ser alcançado");
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_connect(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    peer: JString,
    dial: jboolean,
) -> jboolean {
    let Some((node, peer)) = node(handle).zip(text(&mut env, &peer)) else { return fail(&mut env, "canal fechado") };
    node.connect(peer.as_bytes(), dial != 0).into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_read(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    buffer: JByteArray,
    offset: jint,
    length: jint,
) -> jint {
    let Some(node) = node(handle) else { return -1 };
    if length <= 0 {
        return 0;
    }
    let data: Vec<i8> = node.read((length as usize).min(MOST)).into_iter().map(|byte| byte as i8).collect();
    // Fora do vetor, a própria máquina virtual lança o erro.
    if data.is_empty() || env.set_byte_array_region(&buffer, offset, &data).is_err() { -1 } else { data.len() as jint }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_write(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    buffer: JByteArray,
    offset: jint,
    length: jint,
) {
    let Some(node) = node(handle) else { return fail(&mut env, "canal fechado") };
    let (mut at, end) = (offset, offset.saturating_add(length.max(0)));
    while at < end {
        let mut piece = vec![0i8; ((end - at) as usize).min(MOST)];
        if env.get_byte_array_region(&buffer, at, &mut piece).is_err() {
            return;
        }
        at += piece.len() as jint;
        let piece: Vec<u8> = piece.into_iter().map(|byte| byte as u8).collect();
        if !node.write(&piece) {
            return fail(&mut env, "canal fechado");
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_close(_: JNIEnv, _: JClass, handle: jlong) {
    let gone = NODES.lock().unwrap().remove(&handle);
    if let Some(node) = gone {
        node.close();
    }
}
