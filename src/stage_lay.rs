//! A build inside a sub-step's stage (run/summon.rs `build_in_stage`): it reads the image as the stage
//! left it, while the stage's own words stay in its write map.
use super::image::Image;
use super::writes::Writes;

/// Runs `build` on `img` with `stage`'s words laid (not the hit words at `addr | shadow`); afterwards those words
/// are `img`'s again, unless the build changed one: that one keeps the build's value and leaves `stage`.
pub fn with_stage_laid<T>(img: &mut Image, stage: &mut Writes, shadow: u64, build: impl FnOnce(&mut Image) -> T) -> T {
    let laid: Vec<(u64, u8, u8)> = stage.iter().filter(|(a, _)| a & shadow == 0)
        .filter_map(|(a, b)| Some((a, img.byte(a)?, b))).collect();
    for &(a, _, b) in &laid {
        img.poke(a, b);
    }
    let out = build(img);
    for &(a, was, b) in &laid {
        if img.byte(a) == Some(b) {
            img.poke(a, was);
        } else {
            stage.remove(a);
        }
    }
    out
}

/// Like `with_stage_laid`, but with hits applied too, so a child's first target pick skips what the hit that created it
/// destroyed.
pub fn with_hits_laid<T>(img: &mut Image, stage: &mut Writes, shadow: u64, build: impl FnOnce(&mut Image) -> T) -> T {
    let hits: Vec<(u64, u8, u8)> = stage.iter().filter(|(a, _)| a & shadow != 0)
        .filter_map(|(a, b)| Some((a & !shadow, img.byte(a & !shadow)?, b))).collect();
    let mut changed = Vec::new();
    let out = with_stage_laid(img, stage, shadow, |img| {
        for &(a, _, b) in &hits {
            img.poke(a, b);
        }
        let out = build(img);
        for &(a, was, b) in &hits {
            changed.extend(img.byte(a).filter(|&v| v != b).map(|v| (a, v)));
            img.poke(a, was);
        }
        out
    });
    for (a, v) in changed {
        stage.insert(a | shadow, v);
    }
    out
}
