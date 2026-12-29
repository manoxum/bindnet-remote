//! O mesmo canal direto para o app Android, por JNI. Quem chama espera; o trabalho é todo feito no
//! fio da rede direta. Do lado do Android fica um só fluxo de bytes, como um socket.
mod jni;
mod meet;
mod near;
mod node;
mod pipe;
