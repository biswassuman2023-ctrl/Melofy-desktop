//! Covers: which one is asked for, at which size, and how it comes into the Stage.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::{AlbumId, Rgb};
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer, TimerMode};

use crate::app::App;
use crate::worker::{CoverUse, Job};
use crate::{Ui, atmosphere};

/// Larger pictures cost 3 MB per million pixels twice, in the process and on the graphics card.
const LARGEST: u32 = 1000;

#[derive(Default)]
pub struct CoverState {
    /// The album whose cover the Stage shows or waits for.
    stage: Option<AlbumId>,
    shown: Option<AlbumId>,
    side: u32,
    wanted_side: f32,
    /// Where the next cover starts its way into the Stage: x, y and side.
    fly_from: Option<(AlbumId, [f32; 3])>,
    panel: Option<(AlbumId, Image)>,
}

/// What a panel shows until its cover arrives.
pub fn cached_panel(state: &CoverState, album: AlbumId) -> Option<Image> {
    state.panel.as_ref().filter(|(id, _)| *id == album).map(|(_, image)| image.clone())
}

impl App {
    pub fn wire_stage(self: &Rc<Self>, ui: &Ui) {
        ui.on_stage_size(self.on(|app, side: f32| {
            app.covers.borrow_mut().wanted_side = side;
            // The edge can be dragged; ask once when it rests.
            let ask = app.on(|app, ()| app.ask_stage_cover(false));
            app.timers.cover_size.start(TimerMode::SingleShot, Duration::from_millis(200), move || ask(()));
        }));
        let full = self.on(|app, ()| app.set_full(!app.ui().get_full()));
        ui.on_toggle_full(move || full(()));
        ui.on_resize_column(self.on(|app, width| app.ui().set_column_width(width)));
        ui.set_grain(atmosphere::grain());
    }

    pub fn set_full(self: &Rc<Self>, full: bool) {
        let ui = self.ui();
        if ui.get_full() == full {
            return;
        }
        // Parts glide to their new places only now, not while the window is being resized.
        ui.set_morphing(!self.reduced.get());
        ui.set_full(full);
        // The full Stage hides the list, and a hidden list would swallow every key.
        if full {
            self.list_before_full.set(ui.get_list_focused());
            self.leave_list();
        } else if self.list_before_full.take() {
            self.window.invoke_focus_list();
        }
        let done = self.on(|app, ()| {
            app.ui().set_morphing(false);
            app.lyrics_tick();
            app.atmosphere_tick();
        });
        self.timers.morph.start(TimerMode::SingleShot, Duration::from_millis(300), move || done(()));
        self.lyrics_tick();
        self.atmosphere_tick();
        self.frame_regions();
    }

    /// Remembers where the cover of `album` is on the screen, if the user starts it there.
    pub fn fly_from(&self, album: AlbumId, place: [f32; 3]) {
        self.covers.borrow_mut().fly_from = Some((album, place));
    }

    pub fn stage_cover_for_song(self: &Rc<Self>) {
        let album = self.playing_album();
        let mut covers = self.covers.borrow_mut();
        if covers.stage == album {
            return;
        }
        covers.stage = album;
        covers.side = 0;
        drop(covers);
        match album {
            Some(_) => self.ask_stage_cover(true),
            None => self.each_ui(|ui| ui.set_has_cover(false)),
        }
    }

    fn ask_stage_cover(&self, new: bool) {
        let mut covers = self.covers.borrow_mut();
        let Some(album) = covers.stage else { return };
        let scale = self.window.window().scale_factor();
        let side = (covers.wanted_side.max(88.0) * scale).ceil() as u32;
        let side = self.options.test.cover_side.unwrap_or(side.min(LARGEST));
        // A picture up to a third too large is kept; the renderer scales it down well enough.
        if !new && covers.side >= side && covers.side <= side * 4 / 3 {
            return;
        }
        covers.side = side;
        self.work(Job::Cover { album, side, use_for: CoverUse::Stage });
    }

    pub fn ask_panel_cover(&self, album: AlbumId, side: f32) {
        let side = (side * self.window.window().scale_factor()).ceil() as u32;
        self.work(Job::Cover { album, side, use_for: CoverUse::Panel });
    }

    pub fn cover_arrived(
        self: &Rc<Self>,
        album: AlbumId,
        use_for: CoverUse,
        picture: Option<(SharedPixelBuffer<Rgb8Pixel>, [Rgb; 3])>,
    ) {
        if use_for == CoverUse::Panel {
            let Some((buffer, _)) = picture else { return };
            let image = Image::from_rgb8(buffer);
            self.covers.borrow_mut().panel = Some((album, image.clone()));
            return self.panel_cover(album, image);
        }
        let mut covers = self.covers.borrow_mut();
        if covers.stage != Some(album) {
            return;
        }
        let same = covers.shown.replace(album) == Some(album);
        let fly = covers.fly_from.take().filter(|(id, _)| *id == album).map(|(_, place)| place);
        drop(covers);
        let Some((buffer, fields)) = picture else {
            return self.each_ui(|ui| ui.set_has_cover(false));
        };
        let image = Image::from_rgb8(buffer);
        let ui = self.ui();
        // The same sleeve in another size just takes the place; the first one does not move either.
        let slides = !same && ui.get_has_cover() && !self.hidden();
        if slides {
            ui.set_old_cover(ui.get_cover());
            ui.set_has_old_cover(true);
            if let Some([x, y, side]) = fly {
                ui.set_fly_x(x);
                ui.set_fly_y(y);
                ui.set_fly_side(side);
            }
            ui.set_slide_kind(if fly.is_some() { 1 } else { 2 });
        }
        self.each_ui(|ui| {
            ui.set_cover(image.clone());
            ui.set_has_cover(true);
        });
        if slides {
            ui.set_slide_serial(ui.get_slide_serial() + 1);
            let done = self.on(|app, ()| {
                let ui = app.ui();
                ui.set_slide_kind(0);
                ui.set_has_old_cover(false);
                ui.set_old_cover(Image::default());
            });
            self.timers.slide.start(TimerMode::SingleShot, Duration::from_millis(520), move || done(()));
        }
        if !same {
            self.new_atmosphere(fields);
        }
    }
}
