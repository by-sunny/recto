use crate::colors::{ReadingColors, Rgb};
use crate::glass::Frost;
use crate::job::{Edition, Job, Look, Sheet};
use crate::pixels::{BYTES_PER_PIXEL, Pixels};
use crate::raster::{PixelRect, Raster};
use std::io::{self, Read, Write};
use std::time::Duration;

const GREETING: [u8; 8] = *b"RECTO\0\x00\x01";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TEXT_LIMIT: usize = 64 * 1024;
const REGION_LIMIT: usize = 4096;
const PIXEL_EDGE_LIMIT: u32 = 65_535;
const PICTURE_BYTE_LIMIT: usize = 1 << 30;
const BLOCK: usize = 16;
const BLOCK_BYTES: usize = BLOCK * BYTES_PER_PIXEL;
const PAPER_CHUNK_PIXELS: usize = 4096;

pub(crate) struct Assignment {
    pub painters: usize,
    pub memory_limit: u64,
    pub password: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Ready {
        memory: u64,
    },
    Picture {
        job: u64,
        index: usize,
        pixels: Pixels,
    },
    Finished {
        job: u64,
        effort: Duration,
        memory: u64,
    },
    Failed {
        job: u64,
    },
}

const NO_FROST: Frost = Frost {
    canvas: Rgb::new(0, 0, 0),
    blur_steps: 1,
    saturation_percent: 100,
};

const READY: u8 = 0;
const PICTURE: u8 = 1;
const FINISHED: u8 = 2;
const FAILED: u8 = 3;

pub(crate) fn write_assignment(
    output: &mut impl Write,
    painters: usize,
    memory_limit: u64,
    password: Option<&str>,
) -> io::Result<()> {
    output.write_all(&GREETING)?;
    write_text(output, VERSION)?;
    output.write_all(&(painters as u32).to_le_bytes())?;
    output.write_all(&memory_limit.to_le_bytes())?;
    output.write_all(&[u8::from(password.is_some())])?;
    write_text(output, password.unwrap_or_default())
}

pub(crate) fn read_assignment(input: &mut impl Read) -> io::Result<Assignment> {
    if read_bytes::<8>(input)? != GREETING || read_text(input)? != VERSION {
        return Err(malformed());
    }
    let painters = read_u32(input)? as usize;
    let memory_limit = read_u64(input)?;
    let has_password = read_u8(input)? != 0;
    let password = read_text(input)?;
    Ok(Assignment {
        painters,
        memory_limit,
        password: has_password.then_some(password),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Draw(Job),
    Drop(u64),
    Open(NewDocument),
    Close(Edition),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NewDocument {
    pub edition: Edition,
    pub shared_with: Option<(Edition, usize)>,
    pub rest: Vec<u8>,
}

const DRAW: u8 = 0;
const DROP: u8 = 1;
const OPEN: u8 = 2;
const CLOSE: u8 = 3;

pub(crate) fn write_open(
    output: &mut impl Write,
    edition: Edition,
    shared_with: Option<(Edition, usize)>,
    rest: &[u8],
) -> io::Result<()> {
    let (former, shared) = shared_with.unwrap_or_default();
    output.write_all(&[OPEN, u8::from(shared_with.is_some())])?;
    for value in [edition.0, former.0, shared as u64, rest.len() as u64] {
        output.write_all(&value.to_le_bytes())?;
    }
    output.write_all(rest)
}

fn read_open(input: &mut impl Read) -> io::Result<NewDocument> {
    let is_shared = read_u8(input)? != 0;
    let edition = Edition(read_u64(input)?);
    let former = Edition(read_u64(input)?);
    let shared = usize::try_from(read_u64(input)?).map_err(|_| malformed())?;
    let length = usize::try_from(read_u64(input)?).map_err(|_| malformed())?;
    let mut rest = Vec::with_capacity(length);
    read_exactly(input, length, &mut rest)?;
    Ok(NewDocument {
        edition,
        shared_with: is_shared.then_some((former, shared)),
        rest,
    })
}

pub(crate) fn encode_close(edition: Edition) -> Vec<u8> {
    let mut encoded = vec![CLOSE];
    encoded.extend_from_slice(&edition.0.to_le_bytes());
    encoded
}

pub(crate) fn encode_drop(job: u64) -> Vec<u8> {
    let mut encoded = vec![DROP];
    encoded.extend_from_slice(&job.to_le_bytes());
    encoded
}

pub(crate) fn read_order(input: &mut impl Read) -> io::Result<Order> {
    match read_u8(input)? {
        DRAW => read_job(input).map(Order::Draw),
        DROP => read_u64(input).map(Order::Drop),
        OPEN => read_open(input).map(Order::Open),
        CLOSE => read_u64(input).map(|edition| Order::Close(Edition(edition))),
        _ => Err(malformed()),
    }
}

pub(crate) fn encode_job(job: &Job) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(64 + job.regions.len() * 16);
    encoded.push(DRAW);
    encoded.extend_from_slice(&job.id.to_le_bytes());
    encoded.extend_from_slice(&job.document.0.to_le_bytes());
    encoded.extend_from_slice(&(job.page as u64).to_le_bytes());
    let Sheet { raster, look } = job.sheet;
    encoded.extend_from_slice(&raster.width.to_le_bytes());
    encoded.extend_from_slice(&raster.height.to_le_bytes());
    encoded.push(u8::from(look.annotations));
    encoded.push(u8::from(look.colors.is_some()));
    let colors = look.colors.unwrap_or(ReadingColors::DARK);
    encoded.extend_from_slice(&encode_color(colors.paper));
    encoded.extend_from_slice(&encode_color(colors.ink));
    encoded.push(u8::from(look.frost.is_some()));
    let frost = look.frost.unwrap_or(NO_FROST);
    encoded.extend_from_slice(&encode_color(frost.canvas));
    encoded.extend_from_slice(&frost.blur_steps.to_le_bytes());
    encoded.extend_from_slice(&frost.saturation_percent.to_le_bytes());
    encoded.extend_from_slice(&(job.regions.len() as u32).to_le_bytes());
    for region in &job.regions {
        for value in [region.left, region.top, region.width, region.height] {
            encoded.extend_from_slice(&value.to_le_bytes());
        }
    }
    encoded
}

fn read_job(input: &mut impl Read) -> io::Result<Job> {
    let id = read_u64(input)?;
    let document = Edition(read_u64(input)?);
    let page = usize::try_from(read_u64(input)?).map_err(|_| malformed())?;
    let raster = Raster {
        width: read_u32(input)?,
        height: read_u32(input)?,
    };
    let annotations = read_u8(input)? != 0;
    let recolored = read_u8(input)? != 0;
    let colors = ReadingColors {
        paper: read_color(input)?,
        ink: read_color(input)?,
    };
    let frosted = read_u8(input)? != 0;
    let frost = Frost {
        canvas: read_color(input)?,
        blur_steps: u16::from_le_bytes(read_bytes(input)?),
        saturation_percent: u16::from_le_bytes(read_bytes(input)?),
    };
    let count = read_u32(input)? as usize;
    if count > REGION_LIMIT {
        return Err(malformed());
    }
    let mut regions = Vec::with_capacity(count);
    for _ in 0..count {
        regions.push(PixelRect {
            left: read_u32(input)?,
            top: read_u32(input)?,
            width: read_u32(input)?,
            height: read_u32(input)?,
        });
    }
    Ok(Job {
        id,
        document,
        page,
        sheet: Sheet {
            raster,
            look: Look {
                colors: recolored.then_some(colors),
                annotations,
                frost: frosted.then_some(frost),
                edition: document,
            },
        },
        regions,
    })
}

fn encode_color(color: Rgb) -> [u8; 3] {
    [color.red, color.green, color.blue]
}

fn read_color(input: &mut impl Read) -> io::Result<Rgb> {
    let [red, green, blue] = read_bytes(input)?;
    Ok(Rgb::new(red, green, blue))
}

pub(crate) fn encode_ready(memory: u64) -> Vec<u8> {
    let mut encoded = vec![READY];
    encoded.extend_from_slice(&memory.to_le_bytes());
    encoded
}

pub(crate) fn encode_finished(job: u64, effort: Duration, memory: u64) -> Vec<u8> {
    let mut encoded = vec![FINISHED];
    encoded.extend_from_slice(&job.to_le_bytes());
    encoded.extend_from_slice(&(effort.as_micros() as u64).to_le_bytes());
    encoded.extend_from_slice(&memory.to_le_bytes());
    encoded
}

pub(crate) fn encode_failed(job: u64) -> Vec<u8> {
    let mut encoded = vec![FAILED];
    encoded.extend_from_slice(&job.to_le_bytes());
    encoded
}

pub(crate) fn encode_picture(
    encoded: &mut Vec<u8>,
    job: u64,
    index: usize,
    region: PixelRect,
    paper: [u8; 4],
    bgra: &[u8],
) {
    encoded.clear();
    encoded.push(PICTURE);
    encoded.extend_from_slice(&job.to_le_bytes());
    encoded.extend_from_slice(&(index as u32).to_le_bytes());
    encoded.extend_from_slice(&region.width.to_le_bytes());
    encoded.extend_from_slice(&region.height.to_le_bytes());
    encoded.extend_from_slice(&paper);
    let (blocks, rest) = bgra.as_chunks::<BLOCK_BYTES>();
    let blank: Block = std::array::from_fn(|at| paper[at % BYTES_PER_PIXEL]);
    let mut remaining = blocks;
    while let Some(first) = remaining.first() {
        let kind = BlockKind::of(first, &blank);
        let count = remaining
            .iter()
            .take_while(|block| BlockKind::of(block, &blank) == kind)
            .count();
        let (run, others) = remaining.split_at(count);
        encoded.push(kind as u8);
        encoded.extend_from_slice(&(count as u32).to_le_bytes());
        match kind {
            BlockKind::Blank => {}
            BlockKind::Gray => {
                for block in run {
                    let levels: [u8; BLOCK] = std::array::from_fn(|at| block[at * BYTES_PER_PIXEL]);
                    encoded.extend_from_slice(&levels);
                }
            }
            BlockKind::Color => encoded.extend_from_slice(run.as_flattened()),
        }
        remaining = others;
    }
    encoded.extend_from_slice(rest);
}

type Block = [u8; BLOCK_BYTES];

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum BlockKind {
    Blank,
    Gray,
    Color,
}

impl BlockKind {
    fn of(block: &Block, blank: &Block) -> Self {
        if block == blank {
            return Self::Blank;
        }
        let deviation = block
            .as_chunks::<BYTES_PER_PIXEL>()
            .0
            .iter()
            .fold(0, |sum, [blue, green, red, alpha]| {
                sum | (blue ^ green) | (green ^ red) | !alpha
            });
        if deviation == 0 {
            Self::Gray
        } else {
            Self::Color
        }
    }

    fn read(input: &mut impl Read) -> io::Result<Self> {
        match read_u8(input)? {
            0 => Ok(Self::Blank),
            1 => Ok(Self::Gray),
            2 => Ok(Self::Color),
            _ => Err(malformed()),
        }
    }
}

pub(crate) fn read_reply(input: &mut impl Read) -> io::Result<Reply> {
    Ok(match read_u8(input)? {
        READY => Reply::Ready {
            memory: read_u64(input)?,
        },
        PICTURE => Reply::Picture {
            job: read_u64(input)?,
            index: read_u32(input)? as usize,
            pixels: read_pixels(input)?,
        },
        FINISHED => Reply::Finished {
            job: read_u64(input)?,
            effort: Duration::from_micros(read_u64(input)?),
            memory: read_u64(input)?,
        },
        FAILED => Reply::Failed {
            job: read_u64(input)?,
        },
        _ => return Err(malformed()),
    })
}

fn read_pixels(input: &mut impl Read) -> io::Result<Pixels> {
    let width = read_u32(input)?;
    let height = read_u32(input)?;
    let paper = read_bytes::<4>(input)?;
    let length = width as usize * height as usize * BYTES_PER_PIXEL;
    if width > PIXEL_EDGE_LIMIT || height > PIXEL_EDGE_LIMIT || length > PICTURE_BYTE_LIMIT {
        return Err(malformed());
    }
    let paper_chunk = paper.repeat(PAPER_CHUNK_PIXELS);
    let block_count = length / BLOCK_BYTES;
    let mut bgra = Vec::with_capacity(length);
    let mut levels = Vec::new();
    let mut done = 0;
    while done < block_count {
        let kind = BlockKind::read(input)?;
        let count = read_u32(input)? as usize;
        if count == 0 || done + count > block_count {
            return Err(malformed());
        }
        done += count;
        match kind {
            BlockKind::Blank => {
                let mut missing = count * BLOCK_BYTES;
                while missing > 0 {
                    let part = missing.min(paper_chunk.len());
                    bgra.extend_from_slice(&paper_chunk[..part]);
                    missing -= part;
                }
            }
            BlockKind::Gray => {
                levels.clear();
                read_exactly(input, count * BLOCK, &mut levels)?;
                let (blocks, _) = levels.as_chunks::<BLOCK>();
                for block in blocks {
                    let expanded: Block = std::array::from_fn(|at| {
                        if at % BYTES_PER_PIXEL == 3 {
                            255
                        } else {
                            block[at / BYTES_PER_PIXEL]
                        }
                    });
                    bgra.extend_from_slice(&expanded);
                }
            }
            BlockKind::Color => read_exactly(input, count * BLOCK_BYTES, &mut bgra)?,
        }
    }
    read_exactly(input, length % BLOCK_BYTES, &mut bgra)?;
    Ok(Pixels {
        width,
        height,
        bgra,
    })
}

fn read_exactly(input: &mut impl Read, count: usize, target: &mut Vec<u8>) -> io::Result<()> {
    if input.take(count as u64).read_to_end(target)? == count {
        Ok(())
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

fn write_text(output: &mut impl Write, text: &str) -> io::Result<()> {
    if text.len() > TEXT_LIMIT {
        return Err(malformed());
    }
    output.write_all(&(text.len() as u32).to_le_bytes())?;
    output.write_all(text.as_bytes())
}

fn read_text(input: &mut impl Read) -> io::Result<String> {
    let length = read_u32(input)? as usize;
    if length > TEXT_LIMIT {
        return Err(malformed());
    }
    let mut bytes = Vec::with_capacity(length);
    read_exactly(input, length, &mut bytes)?;
    String::from_utf8(bytes).map_err(|_| malformed())
}

fn read_bytes<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_u8(input: &mut impl Read) -> io::Result<u8> {
    Ok(read_bytes::<1>(input)?[0])
}

fn read_u32(input: &mut impl Read) -> io::Result<u32> {
    Ok(u32::from_le_bytes(read_bytes(input)?))
}

fn read_u64(input: &mut impl Read) -> io::Result<u64> {
    Ok(u64::from_le_bytes(read_bytes(input)?))
}

fn malformed() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: [u8; 4] = [30, 28, 28, 255];

    fn region(width: u32, height: u32) -> PixelRect {
        PixelRect {
            left: 7,
            top: 9,
            width,
            height,
        }
    }

    fn round_trip(width: u32, height: u32, bgra: Vec<u8>) -> usize {
        let mut encoded = Vec::new();
        encode_picture(&mut encoded, 5, 2, region(width, height), PAPER, &bgra);
        let reply = read_reply(&mut encoded.as_slice()).unwrap();
        assert_eq!(
            reply,
            Reply::Picture {
                job: 5,
                index: 2,
                pixels: Pixels {
                    width,
                    height,
                    bgra
                }
            }
        );
        encoded.len()
    }

    #[test]
    fn pictures_survive_the_trip() {
        let blank = PAPER.repeat(101 * 7);
        assert!(round_trip(101, 7, blank.clone()) < 100);
        let mut dotted = blank.clone();
        for at in (0..dotted.len()).step_by(331) {
            dotted[at] = 200;
        }
        round_trip(101, 7, dotted);
        let mut half = blank;
        half[1200..].fill(77);
        round_trip(101, 7, half);
        let grays = (0..101 * 7 * 4)
            .map(|at| {
                if at % 4 == 3 {
                    255
                } else {
                    (at / 4 % 256) as u8
                }
            })
            .collect();
        assert!(round_trip(101, 7, grays) < 101 * 7 + 100);
        let noise = (0..101 * 7 * 4).map(|at| (at * 31 % 251) as u8).collect();
        round_trip(101, 7, noise);
        round_trip(3, 1, vec![9; 12]);
    }

    #[test]
    fn jobs_survive_the_trip() {
        for colors in [None, Some(ReadingColors::SEPIA)] {
            let job = Job {
                id: 77,
                document: Edition(3),
                page: 1234,
                sheet: Sheet {
                    raster: Raster {
                        width: 1190,
                        height: 1684,
                    },
                    look: Look {
                        colors,
                        annotations: colors.is_none(),
                        frost: colors.map(|colors| Frost {
                            canvas: colors.ink,
                            blur_steps: 400,
                            saturation_percent: 170,
                        }),
                        edition: Edition(3),
                    },
                },
                regions: vec![region(10, 20), region(30, 40)],
            };
            let read = read_order(&mut encode_job(&job).as_slice()).unwrap();
            assert_eq!(read, Order::Draw(job));
        }
    }

    #[test]
    fn documents_survive_the_trip() {
        for shared_with in [None, Some((Edition(1), 500))] {
            let mut encoded = Vec::new();
            write_open(&mut encoded, Edition(2), shared_with, b"%PDF").unwrap();
            assert_eq!(
                read_order(&mut encoded.as_slice()).unwrap(),
                Order::Open(NewDocument {
                    edition: Edition(2),
                    shared_with,
                    rest: b"%PDF".to_vec(),
                })
            );
            assert!(read_order(&mut &encoded[..encoded.len() - 1]).is_err());
        }
        let read = read_order(&mut encode_close(Edition(2)).as_slice()).unwrap();
        assert_eq!(read, Order::Close(Edition(2)));
    }

    #[test]
    fn dropped_jobs_are_named() {
        let read = read_order(&mut encode_drop(12).as_slice()).unwrap();
        assert_eq!(read, Order::Drop(12));
        assert!(read_order(&mut [7_u8, 0, 0].as_slice()).is_err());
    }

    #[test]
    fn assignments_survive_the_trip() {
        for password in [None, Some(""), Some("geheim")] {
            let mut encoded = Vec::new();
            write_assignment(&mut encoded, 3, 9, password).unwrap();
            let read = read_assignment(&mut encoded.as_slice()).unwrap();
            assert_eq!((read.painters, read.memory_limit), (3, 9));
            assert_eq!(read.password.as_deref(), password);
        }
    }

    #[test]
    fn damaged_replies_are_refused() {
        let mut encoded = Vec::new();
        let bgra = PAPER.repeat(64 * 64);
        encode_picture(&mut encoded, 1, 0, region(64, 64), PAPER, &bgra);
        for length in 0..encoded.len() {
            assert!(read_reply(&mut &encoded[..length]).is_err());
        }
        for at in 13..encoded.len() {
            let mut damaged = encoded.clone();
            damaged[at] ^= 0xFF;
            let _ = read_reply(&mut damaged.as_slice());
        }
        assert!(read_reply(&mut [99_u8].as_slice()).is_err());
    }
}
