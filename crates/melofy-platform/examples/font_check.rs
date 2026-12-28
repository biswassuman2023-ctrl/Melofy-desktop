//! Draws the two faces of Melofy and mixed scripts, saves the window's own content as PNG.
//!
//! `cargo run -p melofy-platform --example font_check -- <file.png>`

use slint::ComponentHandle;
use std::{fs::File, io::BufWriter};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

slint::slint! {
    #[edition = "1.19"]
    import "../../melofy-ui/fonts/Archivo-Regular.ttf";
    import "../../melofy-ui/fonts/ArchivoCondensed-SemiBold.ttf";
    component Line inherits Text { color: #FFF0F6; font-size: 34px; font-weight: 600; }
    component Tall inherits Line {
        font-family: "Archivo Condensed";
        height: self.font-size * 1.7;
        vertical-alignment: center;
    }
    component Note inherits Text { color: #C9A3B6; font-size: 12px; font-family: "Segoe UI"; }

    export component FontCheck inherits Window {
        title: "Melofy font check";
        background: #160711;
        width: 1180px;
        height: 1010px;
        HorizontalLayout {
            padding: 20px;
            spacing: 24px;
            VerticalLayout {
                alignment: start;
                spacing: 2px;
                Note { text: "Archivo 15, 19 and 27"; }
                Line { font-family: "Archivo"; font-weight: 400; font-size: 15px; text: "Night Drive To Av 1970, 0:11 3:47 10:58"; }
                Line { font-family: "Archivo"; font-weight: 400; font-size: 19px; text: "Night Drive To Av 1970, 0:11 3:47 10:58"; }
                Line { font-family: "Archivo"; font-weight: 400; font-size: 27px; text: "Night Drive To Av 1970"; }
                Note { text: "Archivo Condensed, weight 600: 28, 34, 58"; }
                Line { font-family: "Archivo Condensed"; font-size: 28px; text: "Night Drive To Av 1970"; }
                Line { font-family: "Archivo Condensed"; text: "Night Drive To Av 1970"; }
                Line { font-family: "Archivo Condensed"; font-size: 58px; text: "Night Drive To Av"; }
                Note { text: "Stage 44, artist 72, spine 21"; }
                Line { font-family: "Archivo Condensed"; font-size: 44px; text: "Lanterns over Howrah"; }
                Line { font-family: "Archivo Condensed"; font-size: 72px; text: "Paper Harbour"; }
                Line { font-family: "Archivo Condensed"; font-size: 21px; text: "Slow Rooms, Vol. 2 (Deluxe) – Ærø Łódź İstanbul Ελλάδα Москва"; }
            }
            VerticalLayout {
                alignment: start;
                spacing: 2px;
                Note { text: "Mixed scripts, all with font-family Archivo Condensed, weight 600"; }
                Line { font-family: "Archivo Condensed"; text: "Hindi क्षितिज की रोशनी"; }
                Line { font-family: "Archivo Condensed"; text: "Bengali বৃষ্টির স্বপ্ন"; }
                Line { font-family: "Archivo Condensed"; text: "Tamil கொண்டாட்டம்"; }
                Line { font-family: "Archivo Condensed"; text: "Arabic أغنية الليل الطويل"; }
                Line { font-family: "Archivo Condensed"; text: "Japanese 夜のドライブ"; }
                Line { font-family: "Archivo Condensed"; text: "Korean 밤의 노래"; }
                Line { font-family: "Archivo Condensed"; text: "Chinese 夜曲"; }
                Line { font-family: "Archivo Condensed"; text: "Emoji 🎵 👩‍🎤 🇮🇳 ❤️"; }
                Note { text: "The same without a font-family"; }
                Line { text: "क्षितिज की रोशनी বৃষ্টির স্বপ্ন"; }
                Line { text: "கொண்டாட்டம் أغنية الليل"; }
                Line { text: "夜のドライブ 밤의 노래 🎵"; }
                Note { text: "Archivo Condensed in a text box of 1.7 times the size, centred"; }
                Tall { text: "Hindi क्षितिज की रोशनी"; }
                Tall { text: "Bengali বৃষ্টির স্বপ্ন"; }
                Tall { text: "Arabic أغنية الليل"; }
                Tall { font-size: 21px; text: "Spine क्षितिज की रोशनी বৃষ্টির أغنية"; }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: font_check <file.png>")?;
    let window = FontCheck::new()?;
    let user_window = unsafe { GetForegroundWindow() };
    window.show()?;
    // Give the user's window the focus back as soon as ours is up.
    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
        let _ = unsafe { SetForegroundWindow(user_window) };
    });
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(700), move || {
        if let Some(window) = weak.upgrade() {
            match window.window().take_snapshot() {
                Ok(image) => println!("saved: {:?}", save(&path, &image)),
                Err(error) => println!("no snapshot: {error}"),
            }
        }
        let _ = slint::quit_event_loop();
    });
    slint::run_event_loop()?;
    Ok(())
}

fn save(path: &str, image: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(image.as_bytes())
}
