//! A small picture of what the game's camera shows, without the UI.
//!
//! [`ViewPictures::ask`] for a size; [`ViewPictures::answer`] has the pixels a few frames later, or says there are none
//! (no 3D view, a minimised window). The view is shrunk on the GPU in one pass ([`render`]) after post-processing and
//! before the UI, and read back without waiting for the GPU. The part shown is the largest of the asked shape about the
//! centre; a smaller view is not scaled up.
//!
//! While nobody asks there is no pass, no texture and no buffer. The pipeline compiles in the background at the first
//! question, so that one takes longest; the picture is of the frame the pass ran in.

use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::UVec2;
use bevy_render::RenderApp;

mod render;
#[cfg(test)]
mod tests;

/// The pixels: sRGB, 4 bytes each (RGBA, opaque), rows from the top, no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewPicture {
    pub size: UVec2,
    pub rgba: Vec<u8>,
}

/// A question the render world has yet to see to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ask {
    id: u64,
    size: UVec2,
}

/// Where answers arrive, from whichever thread reads the GPU's memory. Holds the newest question's only.
#[derive(Clone, Debug, Default)]
struct Inbox(Arc<Mutex<Option<Answer>>>);

/// To which question, and its picture if there is one.
type Answer = (u64, Option<ViewPicture>);

impl Inbox {
    fn put(&self, id: u64, picture: Option<ViewPicture>) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.as_ref().is_none_or(|(there, _)| *there < id) {
            *slot = Some((id, picture));
        }
    }

    fn take(&self) -> Option<Answer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Asks for pictures of the game's view, one at a time (module docs).
#[derive(Resource, Debug, Default)]
pub struct ViewPictures {
    renders: bool,
    asks: u64,
    asked: Option<Ask>,
    inbox: Inbox,
}

impl ViewPictures {
    /// There is a renderer; without one nothing is ever answered.
    #[must_use]
    pub fn available(&self) -> bool {
        self.renders
    }

    /// Asks for a picture of `size`; the id goes to [`Self::answer`]. A question still open is given up.
    pub fn ask(&mut self, size: UVec2) -> u64 {
        self.asks += 1;
        self.asked = Some(Ask { id: self.asks, size });
        self.asks
    }

    /// Nobody waits any more: a picture not yet taken is not, one on its way is dropped.
    pub fn cancel(&mut self) {
        self.asked = None;
    }

    /// Answers `id` from outside the pass: a test, or a host that has the picture already.
    pub fn give(&self, id: u64, picture: Option<ViewPicture>) {
        self.inbox.put(id, picture);
    }

    /// The answer to `id`, once. `None` inside: there is no picture, or `id` was given up or answered before.
    pub fn answer(&mut self, id: u64) -> Poll<Option<ViewPicture>> {
        if self.asked.is_none_or(|a| a.id != id) {
            return Poll::Ready(None);
        }
        match self.inbox.take() {
            Some((of, picture)) if of == id => {
                self.asked = None;
                Poll::Ready(picture)
            }
            _ => Poll::Pending,
        }
    }
}

/// [`ViewPictures`] and its pass. After the renderer's plugins.
pub struct ViewPicturePlugin;

impl Plugin for ViewPicturePlugin {
    fn build(&self, app: &mut App) {
        let renders = app.get_sub_app(RenderApp).is_some();
        let pictures = ViewPictures { renders, ..ViewPictures::default() };
        if renders {
            render::build(app, pictures.inbox.clone());
        }
        app.insert_resource(pictures);
    }
}
