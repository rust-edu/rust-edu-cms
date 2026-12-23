//! An encoder for animated GIFs that loop forever, in the format
//! [GIF89a](https://www.w3.org/Graphics/GIF/spec-gif89a.txt).
//!
//! A pixel is the index of its color in one palette, a frame is the pixels of the whole screen, row
//! by row, and the file holds only the rectangle of each frame that the caller names. All arithmetic
//! is on integers, so the same frames give the same bytes on any computer.

use std::fmt;
use std::slice::ChunksExact;

/// How many codes LZW has at most: they grow up to 12 bits.
const CODES: u16 = 1 << 12;

/// The shortest delay of a frame, in hundredths of a second. Browsers slow down a shorter one.
const MIN_DELAY: u16 = 2;

/// The size of the GIF in pixels, which every frame has. Neither side is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    width: u16,
    height: u16,
}

/// A rectangle of the screen, in pixels from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: u16,
    pub top: u16,
    pub width: u16,
    pub height: u16,
}

/// Why the encoder refuses a screen, a palette or a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// A screen without pixels.
    EmptyScreen { width: u16, height: u16 },
    /// A palette of this many colors: none, or more than 256.
    PaletteSize(usize),
    /// A frame with more or fewer pixels than the screen.
    FrameSize { expected: usize, found: usize },
    /// A rectangle without pixels, or not wholly on the screen.
    OutsideScreen { area: Rect, screen: Screen },
    /// A first frame that leaves out a part of the screen, which each viewer would fill its own way.
    PartialFirstFrame(Rect),
    /// A pixel whose color is not in the palette.
    OutsidePalette { color: u8, colors: usize },
    /// A frame that shows for less than 2 hundredths of a second.
    ShortDelay(u16),
    /// A GIF without frames.
    NoFrames,
}

/// A GIF in the making: its screen, its palette and the frames so far.
#[derive(Debug)]
pub struct Encoder {
    screen: Screen,
    colors: usize,
    /// How many bits the index of a color takes.
    color_bits: u8,
    frames: usize,
    bytes: Vec<u8>,
}

impl Screen {
    pub fn new(width: u16, height: u16) -> Result<Self, Error> {
        if width == 0 || height == 0 {
            return Err(Error::EmptyScreen { width, height });
        }
        Ok(Self { width, height })
    }

    /// The whole screen.
    pub fn area(self) -> Rect {
        Rect {
            left: 0,
            top: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// The smallest rectangle that holds every pixel in which two frames differ, or none when they
    /// are the same.
    pub fn changed(self, previous: &[u8], next: &[u8]) -> Result<Option<Rect>, Error> {
        let rows = self.rows(previous)?.zip(self.rows(next)?);
        // The first and the last column and row that differ.
        let mut changed: Option<(u16, u16, u16, u16)> = None;
        for (row, (before, after)) in (0..self.height).zip(rows) {
            // Most rows are the same, and comparing whole rows is fast.
            if before == after {
                continue;
            }
            let mut columns = (0..self.width)
                .zip(before.iter().zip(after))
                .filter(|(_, (before, after))| before != after)
                .map(|(column, _)| column);
            let Some(first) = columns.next() else {
                continue;
            };
            let last = columns.next_back().unwrap_or(first);
            changed = Some(match changed {
                None => (first, last, row, row),
                Some((left, right, top, _)) => (left.min(first), right.max(last), top, row),
            });
        }
        Ok(changed.map(|(left, right, top, bottom)| Rect {
            left,
            top,
            width: right - left + 1,
            height: bottom - top + 1,
        }))
    }

    /// The rows of `frame`, which must have as many pixels as the screen.
    fn rows(self, frame: &[u8]) -> Result<ChunksExact<'_, u8>, Error> {
        let width = usize::from(self.width);
        let (expected, found) = (width * usize::from(self.height), frame.len());
        if found != expected {
            return Err(Error::FrameSize { expected, found });
        }
        Ok(frame.chunks_exact(width))
    }

    /// Whether `area` has pixels, all of them on the screen.
    fn holds(self, area: Rect) -> bool {
        let fits = |start: u16, length: u16, limit: u16| {
            length > 0 && start.checked_add(length).is_some_and(|end| end <= limit)
        };
        fits(area.left, area.width, self.width) && fits(area.top, area.height, self.height)
    }
}

impl Encoder {
    /// Starts a GIF whose palette holds colors as red, green and blue.
    pub fn new(screen: Screen, palette: &[[u8; 3]]) -> Result<Self, Error> {
        let colors = palette.len();
        // The file holds 2, 4, 8 and so on up to 256 colors.
        let color_bits = (1..=8)
            .find(|&bits: &u8| colors > 0 && colors <= 1 << bits)
            .ok_or(Error::PaletteSize(colors))?;

        let mut bytes = b"GIF89a".to_vec();
        bytes.extend(screen.width.to_le_bytes());
        bytes.extend(screen.height.to_le_bytes());
        // One palette for all frames, from colors of 8 bits per channel, and its size.
        bytes.push(0b1111_0000 | (color_bits - 1));
        // The background is color 0, and the shape of a pixel is not given.
        bytes.extend([0, 0]);
        bytes.extend(palette.as_flattened());
        for _ in colors..1 << color_bits {
            bytes.extend([0; 3]);
        }
        // An application extension of 11 bytes, then its data: loop, 0 times, which means forever.
        bytes.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00");
        Ok(Self {
            screen,
            colors,
            color_bits,
            frames: 0,
            bytes,
        })
    }

    /// Adds the part of `frame` in `area`, drawn over the frames before it, which shows for `delay`
    /// hundredths of a second. The first frame needs the whole screen. After an error, the GIF is as
    /// it was before the call.
    pub fn frame(&mut self, frame: &[u8], area: Rect, delay: u16) -> Result<(), Error> {
        let screen = self.screen;
        let rows = screen.rows(frame)?;
        if !screen.holds(area) {
            return Err(Error::OutsideScreen { area, screen });
        }
        if self.frames == 0 && area != screen.area() {
            return Err(Error::PartialFirstFrame(area));
        }
        if delay < MIN_DELAY {
            return Err(Error::ShortDelay(delay));
        }
        let mut codes = Lzw::new(self.color_bits);
        let columns = usize::from(area.left)..usize::from(area.left) + usize::from(area.width);
        for row in rows.skip(area.top.into()).take(area.height.into()) {
            for &color in &row[columns.clone()] {
                if usize::from(color) >= self.colors {
                    let colors = self.colors;
                    return Err(Error::OutsidePalette { color, colors });
                }
                codes.push(color);
            }
        }

        // A graphic control extension of 4 bytes: leave the frame in place after its delay, and draw
        // every pixel, with no transparent color.
        self.bytes.extend([0x21, 0xF9, 4, 0b0000_0100]);
        self.bytes.extend(delay.to_le_bytes());
        self.bytes.extend([0, 0]);
        // An image descriptor: the rectangle, with no palette of its own and its rows in order.
        self.bytes.push(0x2C);
        for side in [area.left, area.top, area.width, area.height] {
            self.bytes.extend(side.to_le_bytes());
        }
        self.bytes.push(0);
        // The image: the bits of a color, then the codes in blocks that start with their length, and
        // an empty block.
        self.bytes.push(codes.color_bits);
        for block in codes.finish().chunks(u8::MAX.into()) {
            self.bytes
                .push(u8::try_from(block.len()).unwrap_or(u8::MAX));
            self.bytes.extend(block);
        }
        self.bytes.push(0);
        self.frames += 1;
        Ok(())
    }

    /// The bytes of the whole GIF.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        if self.frames == 0 {
            return Err(Error::NoFrames);
        }
        self.bytes.push(0x3B);
        Ok(self.bytes)
    }
}

/// The LZW compression of one image. A code stands for a string of pixels: the first codes for each
/// color, then one to empty the table of strings and one to end the image, then one for each string
/// that the image has shown so far. A decoder builds the same table from the codes that it reads.
struct Lzw {
    /// How many bits the codes of the colors take, at least 2.
    color_bits: u8,
    /// The code that empties the table, right after those of the colors.
    clear: u16,
    /// The code of each string made longer by one color, at the string's code times the number of
    /// colors, plus the color.
    longer: Vec<Option<u16>>,
    /// The code of the next string that the table takes.
    next: u16,
    /// How many bits a code takes now.
    code_bits: u8,
    /// The code of the last pixels, which no written code covers yet.
    string: Option<u16>,
    bytes: Vec<u8>,
    /// The bits that do not fill a byte yet, and how many there are.
    bits: u32,
    bit_count: u8,
}

impl Lzw {
    fn new(color_bits: u8) -> Self {
        let color_bits = color_bits.max(2);
        let clear = 1 << color_bits;
        let mut codes = Self {
            color_bits,
            clear,
            longer: vec![None; usize::from(CODES) * usize::from(clear)],
            next: clear + 2,
            code_bits: color_bits + 1,
            string: None,
            bytes: Vec::new(),
            bits: 0,
            bit_count: 0,
        };
        codes.write(clear);
        codes
    }

    /// Adds a pixel, whose color has at most `color_bits` bits.
    fn push(&mut self, color: u8) {
        let Some(string) = self.string else {
            self.string = Some(color.into());
            return;
        };
        let longer = usize::from(string) * usize::from(self.clear) + usize::from(color);
        if let Some(code) = self.longer[longer] {
            self.string = Some(code);
            return;
        }
        self.write_string(string);
        if self.next < CODES {
            self.longer[longer] = Some(self.next);
            self.next += 1;
        } else {
            self.write(self.clear);
            self.longer.fill(None);
            self.next = self.clear + 2;
            self.code_bits = self.color_bits + 1;
        }
        self.string = Some(color.into());
    }

    /// Writes the code of the last pixels and the code that ends the image.
    fn finish(mut self) -> Vec<u8> {
        if let Some(string) = self.string {
            self.write_string(string);
        }
        self.write(self.clear + 1);
        if self.bit_count > 0 {
            let [byte, ..] = self.bits.to_le_bytes();
            self.bytes.push(byte);
        }
        self.bytes
    }

    /// Writes the code of a string. The decoder's table is one string behind: having read this code,
    /// it is about to take the string `next`, and it reads longer codes once `next` needs them.
    fn write_string(&mut self, string: u16) {
        self.write(string);
        if self.next < CODES && self.next == 1 << self.code_bits {
            self.code_bits += 1;
        }
    }

    /// Writes a code after the bits before it, its lowest bit first.
    fn write(&mut self, code: u16) {
        self.bits |= u32::from(code) << self.bit_count;
        self.bit_count += self.code_bits;
        while self.bit_count >= 8 {
            let [byte, ..] = self.bits.to_le_bytes();
            self.bytes.push(byte);
            self.bits >>= 8;
            self.bit_count -= 8;
        }
    }
}

impl fmt::Display for Screen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} × {}", self.width, self.height)
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            left,
            top,
            width,
            height,
        } = self;
        write!(f, "{width} × {height} at ({left}, {top})")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyScreen { width, height } => {
                write!(f, "a screen of {width} × {height} has no pixels")
            }
            Self::PaletteSize(colors) => {
                write!(f, "a palette has 1 to 256 colors, not {colors}")
            }
            Self::FrameSize { expected, found } => {
                write!(f, "a frame has {found} pixels, but the screen {expected}")
            }
            Self::OutsideScreen { area, screen } => write!(
                f,
                "the rectangle of {area} is empty or not wholly on the screen of {screen}"
            ),
            Self::PartialFirstFrame(area) => write!(
                f,
                "the first frame draws only the rectangle of {area}; it must fill the screen"
            ),
            Self::OutsidePalette { color, colors } => write!(
                f,
                "a pixel has color {color}, but the last of the palette's {colors} is {}",
                colors.saturating_sub(1)
            ),
            Self::ShortDelay(delay) => write!(
                f,
                "a frame shows for {delay} hundredths of a second; the least is {MIN_DELAY}"
            ),
            Self::NoFrames => f.write_str("the GIF has no frames"),
        }
    }
}

impl std::error::Error for Error {}
