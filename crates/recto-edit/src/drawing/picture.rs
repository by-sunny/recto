use crate::file::{Body, Dictionary, NewObjects, StreamObject, Value};
use miniz_oxide::deflate::compress_to_vec_zlib;
use recto_document::hayro_syntax::object::ObjectIdentifier;
use std::fmt;
use std::sync::{Arc, OnceLock};

const COMPRESSION_LEVEL: u8 = 6;
const LARGEST_SIDE: u32 = 30_000;
const LARGEST_PIXEL_COUNT: u64 = 100_000_000;
const ORIENTATION_TAG: u16 = 0x0112;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PictureError {
    #[error("the size of the picture does not match its data")]
    WrongSize,
    #[error("the picture is too large")]
    TooLarge,
    #[error("this kind of JPEG has to be decoded first")]
    NeedsDecoding,
}

#[derive(Clone)]
pub struct Picture(Arc<Content>);

struct Content {
    width: u32,
    height: u32,
    data: Data,
}

enum Data {
    Pixels {
        rgba: Vec<u8>,
        compressed: OnceLock<CompressedPixels>,
    },
    Jpeg {
        bytes: Vec<u8>,
        gray: bool,
    },
}

struct CompressedPixels {
    color: Vec<u8>,
    opacity: Option<Vec<u8>>,
}

impl Picture {
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, PictureError> {
        check_size(width, height)?;
        if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
            return Err(PictureError::WrongSize);
        }
        Ok(Self::new(
            width,
            height,
            Data::Pixels {
                rgba,
                compressed: OnceLock::new(),
            },
        ))
    }

    pub fn from_jpeg(bytes: Vec<u8>) -> Result<Self, PictureError> {
        let header = JpegHeader::read(&bytes).ok_or(PictureError::NeedsDecoding)?;
        check_size(header.width, header.height)?;
        let gray = header.components == 1;
        Ok(Self::new(
            header.width,
            header.height,
            Data::Jpeg { bytes, gray },
        ))
    }

    fn new(width: u32, height: u32, data: Data) -> Self {
        Self(Arc::new(Content {
            width,
            height,
            data,
        }))
    }

    pub fn width(&self) -> u32 {
        self.0.width
    }

    pub fn height(&self) -> u32 {
        self.0.height
    }

    pub fn rgba(&self) -> Option<&[u8]> {
        match &self.0.data {
            Data::Pixels { rgba, .. } => Some(rgba),
            Data::Jpeg { .. } => None,
        }
    }

    pub fn jpeg(&self) -> Option<&[u8]> {
        match &self.0.data {
            Data::Pixels { .. } => None,
            Data::Jpeg { bytes, .. } => Some(bytes),
        }
    }

    pub(crate) fn store(&self, objects: &mut NewObjects) -> ObjectIdentifier {
        match &self.0.data {
            Data::Jpeg { bytes, gray } => objects.add(self.image(
                if *gray { "DeviceGray" } else { "DeviceRGB" },
                "DCTDecode",
                bytes,
                None,
            )),
            Data::Pixels { rgba, compressed } => {
                let compressed = compressed.get_or_init(|| compress(rgba));
                let mask = compressed.opacity.as_ref().map(|opacity| {
                    objects.add(self.image("DeviceGray", "FlateDecode", opacity, None))
                });
                objects.add(self.image("DeviceRGB", "FlateDecode", &compressed.color, mask))
            }
        }
    }

    fn image(
        &self,
        color_space: &str,
        filter: &str,
        data: &[u8],
        mask: Option<ObjectIdentifier>,
    ) -> Body {
        let mut dictionary = Dictionary::typed("XObject")
            .with("Subtype", Value::name("Image"))
            .with("Width", Value::Integer(self.width().into()))
            .with("Height", Value::Integer(self.height().into()))
            .with("ColorSpace", Value::name(color_space))
            .with("BitsPerComponent", Value::Integer(8))
            .with("Filter", Value::name(filter));
        if let Some(mask) = mask {
            dictionary.set("SMask", mask);
        }
        Body::Stream(StreamObject {
            dictionary,
            data: data.to_vec(),
        })
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.width(), self.height(), self.rgba(), self.jpeg())
                == (other.width(), other.height(), other.rgba(), other.jpeg())
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Picture({}x{})", self.width(), self.height())
    }
}

fn check_size(width: u32, height: u32) -> Result<(), PictureError> {
    if width == 0 || height == 0 {
        return Err(PictureError::WrongSize);
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > LARGEST_SIDE || height > LARGEST_SIDE || pixels > LARGEST_PIXEL_COUNT {
        return Err(PictureError::TooLarge);
    }
    Ok(())
}

fn compress(rgba: &[u8]) -> CompressedPixels {
    let color: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    let opacity: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect();
    CompressedPixels {
        color: compress_to_vec_zlib(&color, COMPRESSION_LEVEL),
        opacity: opacity
            .iter()
            .any(|value| *value != u8::MAX)
            .then(|| compress_to_vec_zlib(&opacity, COMPRESSION_LEVEL)),
    }
}

struct JpegHeader {
    width: u32,
    height: u32,
    components: u8,
}

impl JpegHeader {
    fn read(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(&[0xFF, 0xD8])?;
        loop {
            let (&[prefix, marker], after) = rest.split_first_chunk::<2>()?;
            if prefix != 0xFF {
                return None;
            }
            if marker == 0xFF {
                rest = &rest[1..];
                continue;
            }
            let (length, _) = after.split_first_chunk::<2>()?;
            let length = usize::from(u16::from_be_bytes(*length));
            let segment = after.get(2..length)?;
            match marker {
                0xE1 if is_turned(segment) => return None,
                0xC0..=0xC2 => return Self::from_frame(segment),
                0xC3..=0xCF if marker != 0xC4 && marker != 0xC8 && marker != 0xCC => return None,
                0xD8..=0xDA => return None,
                _ => {}
            }
            rest = after.get(length..)?;
        }
    }

    fn from_frame(frame: &[u8]) -> Option<Self> {
        let &[precision, high, low, left, right, components, ..] = frame else {
            return None;
        };
        (precision == 8 && matches!(components, 1 | 3)).then(|| Self {
            height: u32::from(u16::from_be_bytes([high, low])),
            width: u32::from(u16::from_be_bytes([left, right])),
            components,
        })
    }
}

fn is_turned(segment: &[u8]) -> bool {
    segment
        .strip_prefix(b"Exif\0\0")
        .and_then(orientation)
        .is_some_and(|orientation| orientation > 1)
}

fn orientation(tiff: &[u8]) -> Option<u16> {
    let little_endian = tiff.starts_with(b"II");
    let short = |position: usize| {
        let bytes = tiff.get(position..)?.first_chunk::<2>()?;
        Some(if little_endian {
            u16::from_le_bytes(*bytes)
        } else {
            u16::from_be_bytes(*bytes)
        })
    };
    let long = |position: usize| {
        let bytes = tiff.get(position..)?.first_chunk::<4>()?;
        Some(if little_endian {
            u32::from_le_bytes(*bytes)
        } else {
            u32::from_be_bytes(*bytes)
        })
    };
    let directory = long(4)? as usize;
    let count = usize::from(short(directory)?);
    (0..count)
        .map(|index| directory + 2 + index * 12)
        .find(|entry| short(*entry) == Some(ORIENTATION_TAG))
        .and_then(|entry| short(entry + 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(orientation: Option<u8>) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        if let Some(orientation) = orientation {
            let mut exif = b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
            exif.extend([orientation, 0, 0]);
            bytes.extend([0xFF, 0xE1, 0, exif.len() as u8 + 2]);
            bytes.extend(exif);
        }
        bytes.extend([0xFF, 0xC0, 0, 11, 8, 0, 20, 0, 30, 3, 1, 0x11, 0]);
        bytes.extend([0xFF, 0xDA]);
        bytes
    }

    #[test]
    fn reads_the_size_of_a_jpeg() {
        let picture = Picture::from_jpeg(jpeg(Some(1))).unwrap();
        assert_eq!((picture.width(), picture.height()), (30, 20));
        assert!(Picture::from_jpeg(jpeg(None)).is_ok());
    }

    #[test]
    fn hands_back_jpegs_that_would_look_wrong() {
        for bytes in [jpeg(Some(6)), b"\xFF\xD8\xFF".to_vec(), Vec::new()] {
            assert_eq!(Picture::from_jpeg(bytes), Err(PictureError::NeedsDecoding));
        }
    }

    #[test]
    fn checks_the_amount_of_pixel_data() {
        assert!(Picture::from_rgba(2, 1, vec![0; 8]).is_ok());
        assert_eq!(
            Picture::from_rgba(2, 1, vec![0; 7]),
            Err(PictureError::WrongSize)
        );
        assert_eq!(
            Picture::from_rgba(40_000, 1, Vec::new()),
            Err(PictureError::TooLarge)
        );
    }
}
