//! O telefone na internet direta entre Bindnets (ver `crate::phone`): o app dá o endereço do
//! computador, lê o estado até haver porta local e fecha quando já não a quer.
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jint, jlong, jstring};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use super::jni::{fail, protector, text};
use crate::home::{self, User};
use crate::phone::{self, State, Target};

/// Um por computador emparelhado, e folga para os que estão a fechar.
const MAX: usize = 16;

struct Meet {
    state: Arc<watch::Sender<State>>,
    work: AbortHandle,
}

impl User for watch::Sender<State> {
    fn stranded(&self) {
        self.send_modify(|now| (now.door, now.ended) = (None, Some("a rede direta falhou".into())));
    }
}

static MEETS: LazyLock<Mutex<HashMap<jlong, Meet>>> = LazyLock::new(Mutex::default);
static NEXT: AtomicI64 = AtomicI64::new(1);

fn open(env: &mut JNIEnv, class: &JClass, address: &JString, stun: &JString, key: &JByteArray, hello: &JString, port: jint) -> Option<jlong> {
    home::start();
    let target = Target {
        address: text(env, address)?.parse().ok()?,
        stun: text(env, stun)?,
        key: env.convert_byte_array(key).ok()?,
        hello: text(env, hello)?,
        port: u16::try_from(port).unwrap_or(0),
    };
    let protect = protector(env, class)?;
    let mut meets = MEETS.lock().unwrap();
    if meets.len() >= MAX {
        return None;
    }
    let state = Arc::new(watch::channel(State::default()).0);
    let user: Arc<dyn User> = state.clone();
    home::watch(Arc::downgrade(&user));
    let work = home::spawn(phone::run(target, protect, state.clone()))?;
    let handle = NEXT.fetch_add(1, Ordering::Relaxed);
    meets.insert(handle, Meet { state, work });
    Some(handle)
}

/// Porta UDP, endereço visto de fora, porta local, segredo em hex e motivo do fim, por linhas.
fn describe(state: &State) -> String {
    let own = state.own.map(|own| own.to_string()).unwrap_or_default();
    let (door, token) = state.door.as_ref().map_or((0, String::new()), |door| (door.port, door.token.iter().map(|byte| format!("{byte:02x}")).collect()));
    format!("{}\n{own}\n{door}\n{token}\n{}", state.local, state.ended.as_deref().unwrap_or_default().replace('\n', " "))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_meet(
    mut env: JNIEnv,
    class: JClass,
    address: JString,
    stun: JString,
    key: JByteArray,
    hello: JString,
    port: jint,
) -> jlong {
    open(&mut env, &class, &address, &stun, &key, &hello, port).unwrap_or_else(|| fail(&mut env, "internet direta indisponível"))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_meetState(mut env: JNIEnv, _: JClass, handle: jlong) -> jstring {
    let found = MEETS.lock().unwrap().get(&handle).map(|meet| describe(&meet.state.borrow()));
    match found.and_then(|state| env.new_string(state).ok()) {
        Some(state) => state.into_raw(),
        None => {
            fail::<()>(&mut env, "ligação fechada");
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bindnet_node_core_direct_NativeDirect_meetClose(_: JNIEnv, _: JClass, handle: jlong) {
    let gone = MEETS.lock().unwrap().remove(&handle);
    if let Some(meet) = gone {
        meet.work.abort();
    }
}
