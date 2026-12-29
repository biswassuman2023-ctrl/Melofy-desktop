//! The cover of the song that plays: small in the bar, large only while it is shown large, and
//! blurred behind everything.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::AlbumId;
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer, TimerMode};

use crate::app::App;
use crate::art::{self, Art, Picture};
use crate::backdrop;
use crate::worker::{CoverUse, Job};
use crate::{Tokens, Ui};

/// Larger pictures cost 4 MB per million pixels.
const LARGEST: u32 = 1400;

#[derive(Default)]
pub struct CoverState {
    /// The album whose cover is shown or waited for.
    playing: Option<AlbumId>,
    shown: Option<AlbumId>,
    /// Side of the picture in the player bar that is there or was asked for.
    small: u32,
    /// The large picture that is there or was asked for.
    large: Option<(AlbumId, u32)>,
    full_side: f32,
    /// Where the next cover starts its way into the bar: x, y and side.
    fly_from: Option<(AlbumId, [f32; 3])>,
    panel: Option<(AlbumId, Image)>,
    page: Option<(Art, Image)>,
    page_asked: Option<(Art, u32)>,
}

/// What a panel shows until its cover arrives.
pub fn cached_panel(state: &CoverState, album: AlbumId) -> Option<Image> {
    state.panel.as_ref().filter(|(id, _)| *id == album).map(|(_, image)| image.clone())
}

impl App {
    pub fn wire_stage(self: &Rc<Self>, ui: &Ui) {
        ui.on_full_size(self.on(|app, side: f32| {
            app.covers.borrow_mut().full_side = side;
            // The window is being resized; ask once when it rests.
            let ask = app.on(|app, ()| {
                if app.covers.borrow().small != app.small_side() {
                    app.ask_small();
                }
                app.ask_large();
            });
            app.timers.cover_size.start(TimerMode::SingleShot, Duration::from_millis(200), move || ask(()));
        }));
        let full = self.on(|app, ()| app.set_full(!app.ui().get_full()));
        ui.on_toggle_full(move || full(()));
    }

    pub fn light(&self) -> bool {
        self.window.global::<Tokens>().get_light()
    }

    /// Before the first picture, so that the window never opens without its background.
    pub fn first_backdrop(&self) {
        self.ui().set_backdrop(self.own_backdrop());
    }

    fn ground(&self) -> Option<backdrop::Ground> {
        let settings = self.settings.borrow();
        backdrop::ground(settings.theme, &settings.own_colour)
    }

    fn own_backdrop(&self) -> Image {
        Image::from_rgb8(backdrop::draw(None, self.ground().as_ref(), self.light()))
    }

    /// The strong colours of the theme, in this and in the mini window.
    pub fn show_accent(&self) {
        let accents = self.ground().as_ref().map(backdrop::accents);
        let set = |tokens: Tokens| {
            let usual = (tokens.get_ink_day(), tokens.get_ink_night());
            let colour = |[r, g, b]: [u8; 3]| slint::Color::from_rgb_u8(r, g, b);
            let (day, night) = accents.map_or(usual, |[day, night]| (colour(day), colour(night)));
            tokens.set_accent_day(day);
            tokens.set_accent_night(night);
        };
        set(self.window.global::<Tokens>());
        if let Some(compact) = &*self.compact.borrow() {
            set(compact.global::<Tokens>());
        }
    }

    /// The theme has changed.
    pub fn theme_changed(self: &Rc<Self>) {
        self.show_accent();
        if self.ground().is_some() {
            self.new_backdrop(self.own_backdrop());
        } else {
            self.ask_small();
        }
    }

    pub fn set_full(self: &Rc<Self>, full: bool) {
        let ui = self.ui();
        if ui.get_full() == full || full && !ui.get_has_song() {
            return;
        }
        self.close_drawer();
        // The full player hides the list, and a hidden list would swallow every key.
        if full {
            self.list_before_full.set(ui.get_list_focused());
            self.leave_list();
        }
        ui.set_full(full);
        if full {
            self.ask_large();
        } else if self.list_before_full.take() {
            self.window.invoke_focus_list();
        }
        let done = self.on(|app, ()| app.drop_large());
        self.timers.morph.start(TimerMode::SingleShot, Duration::from_millis(400), move || done(()));
        self.retry_lyrics();
        self.lyrics_tick();
        self.keep_time();
        self.frame_regions();
    }

    /// Remembers where the cover of `album` is on the screen, if the user starts it there.
    pub fn fly_from(&self, album: AlbumId, place: [f32; 3]) {
        self.covers.borrow_mut().fly_from = Some((album, place));
    }

    pub fn cover_for_song(self: &Rc<Self>) {
        let album = self.playing_album();
        if std::mem::replace(&mut self.covers.borrow_mut().playing, album) == album {
            return;
        }
        self.ask_small();
        self.ask_large();
    }

    fn small_side(&self) -> u32 {
        (self.window.get_bar_side() * self.window.window().scale_factor()).round() as u32
    }

    /// The bar and the background. Also after a change between light and dark.
    pub fn ask_small(self: &Rc<Self>) {
        let side = self.small_side();
        let mut covers = self.covers.borrow_mut();
        covers.small = side;
        let playing = covers.playing;
        drop(covers);
        match playing {
            Some(album) => {
                let own = self.ground().is_some();
                self.work(Job::Song { album, side, light: self.light(), backdrop: !own });
            }
            None => {
                self.each_ui(|ui| {
                    ui.set_small_cover(Image::default());
                    ui.set_cover(Image::default());
                });
                self.covers.borrow_mut().shown = None;
                self.new_backdrop(self.own_backdrop());
            }
        }
    }

    fn shows_large(&self) -> bool {
        self.ui().get_full() || self.compact.borrow().is_some()
    }

    pub fn ask_large(&self) {
        if !self.shows_large() {
            return;
        }
        let mut covers = self.covers.borrow_mut();
        let Some(album) = covers.playing else { return };
        let side = if self.compact.borrow().is_some() { 268.0 } else { covers.full_side.max(84.0) };
        let side = (side * self.window.window().scale_factor()).round() as u32;
        let side = self.options.test.cover_side.unwrap_or(side.min(LARGEST));
        if covers.large == Some((album, side)) {
            return;
        }
        covers.large = Some((album, side));
        drop(covers);
        self.work(Job::Cover { art: Art::One(album), side, use_for: CoverUse::Large });
        if self.ui().get_cover().size().width == 0 {
            self.each_ui(|ui| ui.set_cover(self.stand_in(side)));
        }
    }

    /// The small cover, softly enlarged, until a larger one is there.
    fn stand_in(&self, side: u32) -> Image {
        let small = self.ui().get_small_cover().to_rgba8();
        small.map(|small| Image::from_rgba8(art::fit(small, side))).unwrap_or_default()
    }

    /// Nobody sees the large picture any more, so its memory is given back.
    pub fn drop_large(&self) {
        if !self.shows_large() {
            self.covers.borrow_mut().large = None;
            self.each_ui(|ui| ui.set_cover(Image::default()));
        }
    }

    pub fn ask_panel_cover(&self, album: AlbumId, side: f32) {
        let side = (side * self.window.window().scale_factor()).round() as u32;
        self.work(Job::Cover { art: Art::One(album), side, use_for: CoverUse::Panel });
    }

    /// The picture in the head of a page, or none.
    pub fn page_cover(&self, art: Option<Art>, side: f32) {
        let side = (side * self.window.window().scale_factor()).round() as u32;
        let mut covers = self.covers.borrow_mut();
        let ready =
            art.and_then(|art| covers.page.as_ref().filter(|(id, _)| *id == art).map(|(_, image)| image.clone()));
        if ready.is_none() {
            covers.page = None;
        }
        self.ui().set_page_cover(ready.unwrap_or_default());
        let wish = art.map(|art| (art, side));
        if covers.page_asked != wish {
            covers.page_asked = wish;
            if let Some((art, side)) = wish {
                self.work(Job::Cover { art, side, use_for: CoverUse::Page });
            }
        }
    }

    pub fn cover_arrived(self: &Rc<Self>, art: Art, use_for: CoverUse, picture: Option<Picture>) {
        let Some(image) = picture.map(Image::from_rgba8) else { return };
        let mut covers = self.covers.borrow_mut();
        match (use_for, art) {
            (CoverUse::Panel, Art::One(album)) => {
                covers.panel = Some((album, image.clone()));
                drop(covers);
                self.panel_cover(album, image);
            }
            (CoverUse::Page, _) if covers.page_asked.is_some_and(|(id, _)| id == art) => {
                covers.page = Some((art, image.clone()));
                self.ui().set_page_cover(image);
            }
            (CoverUse::Large, Art::One(album)) if covers.playing == Some(album) => {
                drop(covers);
                if self.shows_large() {
                    self.each_ui(|ui| ui.set_cover(image.clone()));
                }
            }
            _ => {}
        }
    }

    /// The small cover of a song and the background made from it.
    pub fn song_cover_arrived(
        self: &Rc<Self>,
        album: AlbumId,
        small: Option<Picture>,
        backdrop: Option<SharedPixelBuffer<Rgb8Pixel>>,
    ) {
        let mut covers = self.covers.borrow_mut();
        if covers.playing != Some(album) {
            return;
        }
        let first = covers.shown.is_none();
        let same = covers.shown.replace(album) == Some(album);
        let fly = covers.fly_from.take().filter(|(id, _)| *id == album).map(|(_, place)| place);
        drop(covers);
        if let Some(backdrop) = backdrop.filter(|_| self.ground().is_none()) {
            self.new_backdrop(Image::from_rgb8(backdrop));
        }
        let image = small.map(Image::from_rgba8).unwrap_or_default();
        let ui = self.ui();
        // The first cover does not move, and neither does the same one in other colours.
        let slides = !same && !self.hidden() && (!first || fly.is_some());
        let flies = fly.filter(|_| slides && !ui.get_full() && !self.reduced.get());
        if slides {
            let large = ui.get_cover();
            ui.set_old_small_cover(if large.size().width > 0 { large } else { ui.get_small_cover() });
            if let Some([x, y, side]) = flies {
                ui.set_fly_x(x);
                ui.set_fly_y(y);
                ui.set_fly_side(side);
            }
            ui.set_slide_kind(if flies.is_some() { 1 } else { 2 });
        }
        ui.set_small_cover(image.clone());
        if let Some([_, _, side]) = flies {
            ui.set_fly_cover(self.stand_in((side * self.window.window().scale_factor()).round() as u32));
        }
        // The large one of this song follows.
        let large = self.covers.borrow().large.filter(|_| self.shows_large()).map(|(_, side)| side);
        let large = large.map_or_else(Image::default, |side| self.stand_in(side));
        self.each_ui(|ui| {
            ui.set_small_cover(image.clone());
            if !same {
                ui.set_cover(large.clone());
            }
        });
        if slides {
            ui.set_slide_serial(ui.get_slide_serial() + 1);
            let done = self.on(|app, ()| {
                let ui = app.ui();
                ui.set_slide_kind(0);
                ui.set_old_small_cover(Image::default());
                ui.set_fly_cover(Image::default());
            });
            self.timers.slide.start(TimerMode::SingleShot, Duration::from_millis(520), move || done(()));
        }
    }

    /// Fades from the old background to the new one. The old one is forgotten afterwards.
    fn new_backdrop(self: &Rc<Self>, image: Image) {
        let fades = !self.hidden();
        self.each_ui(|ui| {
            if fades {
                ui.set_old_backdrop(ui.get_backdrop());
            }
            ui.set_backdrop(image.clone());
            if fades {
                ui.set_backdrop_serial(ui.get_backdrop_serial() + 1);
            }
        });
        let done = self.on(|app, ()| app.each_ui(|ui| ui.set_old_backdrop(Image::default())));
        self.timers.backdrop.start(TimerMode::SingleShot, Duration::from_millis(520), move || done(()));
    }
}
