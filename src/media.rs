use anyhow::{Result, ensure};
use image::{
    Delay, Frame, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer};
use rusty_h264::{Encoder, EncoderConfig, YuvFrame};
use std::{fs::File, io::BufWriter, path::Path};
type Out = BufWriter<File>;

fn yuv(im: &RgbaImage) -> YuvFrame {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let mut f = YuvFrame::black(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = &im.as_raw()[4 * i..];
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            f.y[i] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
            if (x | y) & 1 == 0 {
                let j = y / 2 * (w / 2) + x / 2;
                f.u[j] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
                f.v[j] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
            }
        }
    }
    f
}
pub enum Movie {
    Gif(GifEncoder<File>),
    Video(Box<Encoder>, Mp4Writer<Out>, u64),
}
impl Movie {
    pub fn open(path: &Path, gif: bool, w: u32, h: u32) -> Result<Self> {
        let f = File::create_new(path)?;
        if gif {
            let mut g = GifEncoder::new_with_speed(f, 20);
            g.set_repeat(Repeat::Infinite)?;
            return Ok(Self::Gif(g));
        }
        let mut cfg = EncoderConfig::baseline(w as usize, h as usize);
        cfg.qp = 29;
        cfg.gop_size = 45;
        cfg.framerate = 15.;
        let enc = Encoder::new(cfg).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let writer = Mp4Writer::write_start(
            BufWriter::new(f),
            &Mp4Config {
                major_brand: "isom".parse()?,
                minor_version: 512,
                compatible_brands: vec!["isom".parse()?, "avc1".parse()?],
                timescale: 1000,
            },
        )?;
        Ok(Self::Video(Box::new(enc), writer, 0))
    }
    pub fn push(&mut self, img: RgbaImage, ms: u32) -> Result<()> {
        match self {
            Self::Gif(g) => g.encode_frame(Frame::from_parts(
                img,
                0,
                0,
                Delay::from_numer_denom_ms(ms, 1),
            ))?,
            Self::Video(enc, m, t) => {
                let avc = enc.encode(&yuv(&img));
                let mut cfg = AvcConfig {
                    width: img.width() as u16,
                    height: img.height() as u16,
                    ..Default::default()
                };
                let mut data = vec![];
                let mut key = false;
                for n in rusty_h264_common::nal::split_annex_b(&avc) {
                    if n.is_empty() {
                        continue;
                    }
                    match n[0] & 31 {
                        7 => cfg.seq_param_set = n.to_vec(),
                        8 => cfg.pic_param_set = n.to_vec(),
                        kind => {
                            key |= kind == 5;
                            data.extend((n.len() as u32).to_be_bytes());
                            data.extend(n);
                        }
                    }
                }
                if *t == 0 {
                    ensure!(
                        cfg.seq_param_set.len() >= 4 && !cfg.pic_param_set.is_empty(),
                        "Missing AVC headers"
                    );
                    m.add_track(&cfg.into())?;
                }
                m.write_sample(
                    1,
                    &Mp4Sample {
                        start_time: *t,
                        duration: ms,
                        rendering_offset: 0,
                        is_sync: key,
                        bytes: data.into(),
                    },
                )?;
                *t += ms as u64;
            }
        }
        Ok(())
    }
    pub fn finish(self) -> Result<()> {
        if let Self::Video(_, mut m, _) = self {
            m.write_end()?;
            use std::io::Write;
            m.into_writer().flush()?;
        }
        Ok(())
    }
}

pub fn demo(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for gif in [true, false] {
        let file = dir.join(if gif { "test.gif" } else { "test.mp4" });
        let mut m = Movie::open(&file, gif, 160, 96)?;
        for i in 0..12 {
            m.push(
                RgbaImage::from_fn(160, 96, |x, y| {
                    image::Rgba([(x + i * 6) as u8, (y * 2) as u8, 130, 255])
                }),
                100,
            )?;
        }
        m.finish()?;
        ensure!(file.metadata()?.len() > 100);
        if !gif {
            let r = mp4::Mp4Reader::read_header(File::open(&file)?, file.metadata()?.len())?;
            ensure!(r.sample_count(1)? == 12);
        } else {
            use image::AnimationDecoder;
            ensure!(
                image::codecs::gif::GifDecoder::new(std::io::BufReader::new(File::open(&file)?))?
                    .into_frames()
                    .collect_frames()?
                    .len()
                    == 12
            );
        }
    }
    println!("12 GIF and MP4 frames verified");
    Ok(())
}

#[test]
fn media_round_trip_and_prevent_overwrite() -> Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pinlite-media-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir(&temp)?;
    demo(&temp)?;
    let before = std::fs::read(temp.join("test.gif"))?;
    assert!(demo(&temp).is_err());
    assert_eq!(before, std::fs::read(temp.join("test.gif"))?);
    for name in ["test.gif", "test.mp4"] {
        std::fs::remove_file(temp.join(name))?;
    }
    std::fs::remove_dir(temp)?;
    Ok(())
}
