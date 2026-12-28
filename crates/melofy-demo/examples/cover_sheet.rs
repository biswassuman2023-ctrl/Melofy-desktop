//! Writes contact sheets of the covers as PNG, to judge them by eye.
//!
//! `cargo run --release -p melofy-demo --example cover_sheet -- <folder> [first album] [covers] [side]`

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

use melofy_api::{AlbumId, Library};
use melofy_demo::DemoLibrary;

const COLUMNS: u32 = 6;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("give a folder")?);
    let mut number = |standard: u32| args.next().map_or(Ok(standard), |a| a.parse::<u32>());
    let (first, count, side) = (number(0)?, number(24)?, number(200)?);
    let library = DemoLibrary::new(None);
    let gap = if count == 1 { 0 } else { 8 };
    let (columns, rows) = (COLUMNS.min(count), count.div_ceil(COLUMNS));
    // Below each cover a strip in the colour of its spine.
    let strip = if count == 1 { 0 } else { 16 };
    let (width, height) = (columns * (side + gap) + gap, rows * (side + strip + gap) + gap);
    let mut sheet = [0x27, 0x0D, 0x20, 255].repeat((width * height) as usize);
    for i in 0..count {
        let id = AlbumId(first + i);
        let (Some(cover), Some(album)) = (library.cover(id, side), library.album(id)) else { continue };
        let (x, y) = (gap + i % columns * (side + gap), gap + i / columns * (side + strip + gap));
        for row in 0..side + strip {
            let to = (((y + row) * width + x) * 4) as usize;
            let target = &mut sheet[to..to + side as usize * 4];
            if row < side {
                target.copy_from_slice(&cover.rgba[(row * side * 4) as usize..][..side as usize * 4]);
            } else {
                target.copy_from_slice(&[album.spine.0, album.spine.1, album.spine.2, 255].repeat(side as usize));
            }
        }
    }
    let path = folder.join(format!("covers-{first}-{count}-{side}.png"));
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(&path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&sheet)?;
    println!("{}", path.display());
    Ok(())
}
