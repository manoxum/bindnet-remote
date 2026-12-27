//! Por onde vão os dados pesados: ficheiros e serviços, que cedem o lugar ao controle.
use super::Set;
use crate::link::Session;
use crate::link::route::{self, Route};

impl Set {
    /// Por onde podem ir blocos de ficheiro, todos ao mesmo tempo, o melhor primeiro. Com o
    /// controle em uso, fica-lhe o seu meio; só sem outro é que os ficheiros o partilham.
    pub fn bulk(&self) -> Vec<Route> {
        let taken = self.taken();
        self.spare(taken.as_deref())
    }

    /// Meio que o controle ou a imagem está a usar agora.
    pub fn taken(&self) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        let session = if state.watching { Session::Display } else { Session::Control };
        state.busy().then(|| state.choose(session).or_else(|| state.choose(Session::Control))).flatten().map(|link| link.medium.name.clone())
    }

    /// O mesmo para os serviços, que também dão a vez ao som sem imagem nem gestos.
    pub fn taken_or_playing(&self) -> Option<String> {
        self.taken().or_else(|| self.links().into_iter().find(|link| link.playing()).map(|link| link.medium.name.clone()))
    }

    /// Canais para dados pesados, a deixar livre o meio `taken`.
    pub fn spare(&self, taken: Option<&str>) -> Vec<Route> {
        route::spare(self.links(), taken)
    }
}
