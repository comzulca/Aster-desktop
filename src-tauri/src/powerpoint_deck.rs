//! Closed authoring data. The output accepts only canonical pictures supplied by
//! the caller's isolated image-validation seam.
#[path = "powerpoint_deck/presentationml.rs"]
mod presentationml;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

const INVALID: &str = "powerpoint_deck_invalid";
pub(crate) const INVALID_PICTURE: &str = "powerpoint_picture_invalid";
pub(crate) const MAX_IMAGE_BYTES: usize = 768 * 1024;
const MAX_TOTAL_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_IMAGES: usize = 4;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeckExport {
    version: u32,
    title: String,
    theme: Theme,
    slides: Vec<Slide>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Executive,
    Editorial,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "layout", rename_all = "lowercase", deny_unknown_fields)]
enum Slide {
    Cover {
        title: String,
        subtitle: String,
    },
    Bullets {
        title: String,
        bullets: Vec<String>,
    },
    Table {
        title: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Chart {
        title: String,
        series: String,
        points: Vec<ChartPoint>,
    },
    Picture {
        title: String,
        picture: Picture,
        alt: String,
        caption: String,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChartPoint {
    label: String,
    value: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Picture {
    pub png: String,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    pub(crate) fn canonical(png: &[u8], width: u32, height: u32) -> Result<Self> {
        if png.len() > MAX_IMAGE_BYTES || !valid_image_shape(width, height) {
            return Err(INVALID_PICTURE);
        }
        if inspect_png(png)? != (width, height) {
            return Err(INVALID_PICTURE);
        }
        Ok(Self {
            png: STANDARD.encode(png),
            width,
            height,
        })
    }

    fn decode(&self) -> Result<Vec<u8>> {
        if self.png.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4
            || !valid_image_shape(self.width, self.height)
        {
            return Err(INVALID_PICTURE);
        }
        let bytes = STANDARD.decode(&self.png).map_err(|_| INVALID_PICTURE)?;
        if bytes.len() > MAX_IMAGE_BYTES || inspect_png(&bytes)? != (self.width, self.height) {
            return Err(INVALID_PICTURE);
        }
        Ok(bytes)
    }
}

fn inspect_png(bytes: &[u8]) -> Result<(u32, u32)> {
    let header = bytes.get(..24).ok_or(INVALID_PICTURE)?;
    if &header[..16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" {
        return Err(INVALID_PICTURE);
    }
    let width = u32::from_be_bytes(header[16..20].try_into().map_err(|_| INVALID_PICTURE)?);
    let height = u32::from_be_bytes(header[20..24].try_into().map_err(|_| INVALID_PICTURE)?);
    Ok((width, height))
}

fn valid_image_shape(width: u32, height: u32) -> bool {
    (1..=2048).contains(&width) && (1..=2048).contains(&height) && width * height <= 2_500_000
}

fn plain(input: &str, cap: usize, optional: bool) -> bool {
    (optional || !input.is_empty())
        && input.trim() == input
        && input.len() <= cap * 3
        && input.encode_utf16().count() <= cap
        && !input
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\u{fffe}' | '\u{ffff}'))
}

impl Slide {
    fn title(&self) -> &str {
        match self {
            Self::Cover { title, .. }
            | Self::Bullets { title, .. }
            | Self::Table { title, .. }
            | Self::Chart { title, .. }
            | Self::Picture { title, .. } => title,
        }
    }

    fn valid(&self) -> bool {
        let cap = if matches!(self, Self::Cover { .. }) {
            80
        } else {
            64
        };
        plain(self.title(), cap, false)
            && match self {
                Self::Cover { subtitle, .. } => plain(subtitle, 96, true),
                Self::Bullets { bullets, .. } => {
                    (1..=5).contains(&bullets.len())
                        && bullets.iter().all(|line| plain(line, 88, false))
                }
                Self::Table { headers, rows, .. } => {
                    (1..=4).contains(&headers.len())
                        && headers.iter().all(|cell| plain(cell, 32, false))
                        && (1..=6).contains(&rows.len())
                        && rows.iter().all(|row| {
                            row.len() == headers.len()
                                && row.iter().all(|cell| plain(cell, 32, true))
                        })
                }
                Self::Chart { series, points, .. } => {
                    plain(series, 28, false)
                        && (1..=6).contains(&points.len())
                        && points.iter().all(|point| {
                            plain(&point.label, 26, false)
                                && point.value.is_finite()
                                && (0.0..=9_999_999.99).contains(&point.value)
                                && ((point.value * 100.0).round() - point.value * 100.0).abs()
                                    < 0.000_001
                        })
                }
                Self::Picture { alt, caption, .. } => {
                    plain(alt, 100, false) && plain(caption, 84, true)
                }
            }
    }
}

impl DeckExport {
    pub(crate) fn archive(
        &self,
        admit_picture: impl Fn(&Picture, &[u8]) -> Result<()>,
    ) -> Result<(Vec<u8>, serde_json::Value)> {
        if self.version != 1
            || !plain(&self.title, 80, false)
            || !(1..=20).contains(&self.slides.len())
            || !self.slides.iter().all(Slide::valid)
        {
            return Err(INVALID);
        }
        let mut images = Vec::with_capacity(self.slides.len());
        let mut count = 0;
        let mut size = 0;
        for slide in &self.slides {
            if let Slide::Picture { picture, .. } = slide {
                count += 1;
                if count > MAX_IMAGES {
                    return Err(INVALID_PICTURE);
                }
                let bytes = picture.decode()?;
                size += bytes.len();
                if size > MAX_TOTAL_IMAGE_BYTES {
                    return Err(INVALID_PICTURE);
                }
                images.push(Some(bytes));
            } else {
                images.push(None);
            }
        }
        for (slide, decoded) in self.slides.iter().zip(&images) {
            if let (Slide::Picture { picture, .. }, Some(bytes)) = (slide, decoded) {
                admit_picture(picture, bytes)?;
            }
        }
        let review = self.review_input(&images)?;
        let archive = presentationml::archive(self, &images).ok_or(INVALID)?;
        Ok((archive, review))
    }

    fn review_input(&self, images: &[Option<Vec<u8>>]) -> Result<serde_json::Value> {
        use sha2::{Digest, Sha256};
        let mut view = serde_json::to_value(self).map_err(|_| INVALID)?;
        for (index, bytes) in images.iter().enumerate() {
            if let Some(bytes) = bytes {
                let hash: String = Sha256::digest(bytes)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                let picture = view["slides"][index]["picture"]
                    .as_object_mut()
                    .ok_or(INVALID)?;
                picture.remove("png");
                picture.insert("bytes".into(), serde_json::json!(bytes.len()));
                picture.insert("sha256".into(), serde_json::json!(hash));
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
#[path = "powerpoint_deck/tests.rs"]
mod tests;
