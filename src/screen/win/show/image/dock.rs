//! A imagem dá lugar à doca, também quando já não chega nenhuma.
use super::Sight;
use super::decode::Frame;
use super::flow::Flow;

impl<T: Fn(Sight)> Flow<T> {
    /// A doca abriu, cresceu ou fechou.
    pub(super) fn follow_dock(&mut self) {
        let kept = self.room.kept();
        let Some(picture) = self.picture.as_mut() else { return };
        picture.presenter.keep(kept);
        if std::mem::replace(&mut self.kept, kept) == kept {
            return;
        }
        // Sem dizer que chegou uma imagem: é a mesma de há pouco.
        if let Some(Err(problem)) = self.seen.as_ref().map(|frame| picture.presenter.show(frame)) {
            self.fail(&problem);
        }
    }

    pub fn present(&mut self, frame: Frame) {
        let Some(picture) = &mut self.picture else { return };
        match picture.presenter.show(&frame) {
            Ok(()) => {
                (self.tell)(Sight::Arrived(frame.form.shown[2], frame.form.shown[3]));
                self.seen = Some(frame);
            }
            Err(problem) => {
                drop(frame);
                self.fail(&problem);
            }
        }
    }
}
