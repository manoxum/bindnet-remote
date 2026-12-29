//! Canal direto entre dois nós pela internet. Os dois trocam endereços e o resumo do certificado
//! por um canal já autenticado (ROUTES), batem à porta um do outro ao mesmo tempo para abrir
//! caminho nos routers, e ligam-se por QUIC. Quem são prova-se depois, por dentro, com o acordo.
#[cfg(feature = "android")]
mod android;
pub mod home;
pub mod meeting;
pub mod near;
pub mod path;
pub mod phone;
pub mod quic;
