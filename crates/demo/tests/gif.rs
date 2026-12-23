//! Encodes GIFs and reads them back with a decoder of its own, which refuses whatever the encoder
//! should not write.

use edu_demo::gif::{Encoder, Error, Rect, Screen};

/// A GIF as the decoder below reads it.
struct Gif {
    width: u16,
    height: u16,
    palette: Vec<[u8; 3]>,
    images: Vec<Image>,
}

struct Image {
    delay: u16,
    area: Rect,
    /// The bits of a color, which the image data starts with.
    color_bits: u8,
    pixels: Vec<u8>,
    /// How many codes the table held at each clear code but the first.
    clears: Vec<usize>,
}

/// The bytes that the decoder has not read yet.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> &'a [u8] {
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        taken
    }

    fn byte(&mut self) -> u8 {
        self.take(1)[0]
    }

    fn number(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }

    fn expect(&mut self, expected: &[u8]) {
        assert_eq!(self.take(expected.len()), expected);
    }
}

/// Reads a GIF with one palette that loops forever, and nothing after its trailer.
fn decode(gif: &[u8]) -> Gif {
    let mut bytes = Bytes(gif);
    bytes.expect(b"GIF89a");
    let (width, height) = (bytes.number(), bytes.number());
    let flags = bytes.byte();
    assert_eq!(flags & 0b1111_1000, 0b1111_0000, "{flags:08b}");
    bytes.expect(&[0, 0]);
    let colors = 2 << (flags & 0b111);
    let palette = bytes.take(3 * colors).as_chunks().0.to_vec();
    bytes.expect(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00");
    let mut images = Vec::new();
    while bytes.0.len() > 1 {
        bytes.expect(&[0x21, 0xF9, 4, 0b0000_0100]);
        let delay = bytes.number();
        bytes.expect(&[0, 0, 0x2C]);
        images.push(image(&mut bytes, delay));
    }
    bytes.expect(&[0x3B]);
    Gif {
        width,
        height,
        palette,
        images,
    }
}

fn image(bytes: &mut Bytes, delay: u16) -> Image {
    let area = Rect {
        left: bytes.number(),
        top: bytes.number(),
        width: bytes.number(),
        height: bytes.number(),
    };
    bytes.expect(&[0]);
    let color_bits = bytes.byte();
    let mut data = Vec::new();
    let mut full = true;
    loop {
        let length = bytes.byte();
        if length == 0 {
            break;
        }
        assert!(full, "only the last block may be shorter than 255 bytes");
        full = length == 255;
        data.extend(bytes.take(length.into()));
    }
    let (pixels, clears) = decompress(color_bits, &data);
    assert_eq!(
        pixels.len(),
        usize::from(area.width) * usize::from(area.height)
    );
    Image {
        delay,
        area,
        color_bits,
        pixels,
        clears,
    }
}

/// The pixels of LZW codes, and how many codes the table held at each clear code but the first.
fn decompress(color_bits: u8, data: &[u8]) -> (Vec<u8>, Vec<usize>) {
    assert!((2..=8).contains(&color_bits), "{color_bits}");
    let clear = 1 << color_bits;
    let end = clear + 1;
    // The string of each code, with none for the clear and end codes.
    let mut start: Vec<Vec<u8>> = (0..=u8::MAX).take(clear).map(|color| vec![color]).collect();
    start.extend([Vec::new(), Vec::new()]);

    let mut at = 0;
    let mut read = |bits: usize| {
        let code = (at..at + bits).rev().fold(0, |code, bit| {
            code << 1 | usize::from(data[bit / 8] >> (bit % 8) & 1)
        });
        at += bits;
        (code, at)
    };
    let mut bits = usize::from(color_bits) + 1;
    assert_eq!(read(bits).0, clear, "the first code empties the table");
    let mut table = start.clone();
    let mut last: Option<Vec<u8>> = None;
    let (mut pixels, mut clears) = (Vec::new(), Vec::new());
    let read_bits = loop {
        let (code, read_bits) = read(bits);
        if code == end {
            break read_bits;
        }
        if code == clear {
            clears.push(table.len());
            table.clone_from(&start);
            bits = usize::from(color_bits) + 1;
            last = None;
            continue;
        }
        let string = if code < table.len() {
            table[code].clone()
        } else {
            // The one string that the table does not have yet: the last one and its first color.
            assert_eq!(code, table.len(), "a code that no string has");
            let mut string = last.clone().unwrap_or_default();
            assert!(!string.is_empty(), "no string comes before it");
            string.push(string[0]);
            string
        };
        if let Some(mut longer) = last.take()
            && table.len() < 4096
        {
            longer.push(string[0]);
            table.push(longer);
        }
        if table.len() == 1 << bits && bits < 12 {
            bits += 1;
        }
        pixels.extend(&string);
        last = Some(string);
    };
    assert_eq!(read_bits.div_ceil(8), data.len(), "bytes after the end");
    let unused = data
        .last()
        .map(|last| u32::from(*last) >> ((read_bits - 1) % 8 + 1));
    assert_eq!(unused, Some(0), "bits after the end");
    (pixels, clears)
}

/// A palette of `count` different colors.
fn palette(count: u16) -> Vec<[u8; 3]> {
    (1..=count)
        .map(|color| {
            let [low, high] = color.to_le_bytes();
            [low, high, 255 - low]
        })
        .collect()
}

/// Bytes that look random and are the same in every run: xorshift64 with a fixed seed.
struct Random(u64);

impl Random {
    fn new() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }

    fn byte(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.to_le_bytes()[3]
    }

    fn below(&mut self, limit: u16) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()]) % limit
    }

    /// Pixels of the colors up to `last`, which is one less than a power of two.
    fn pixels(&mut self, count: usize, last: u8) -> Vec<u8> {
        (0..count).map(|_| self.byte() & last).collect()
    }
}

/// The GIF of one frame of `width` × `height`.
fn still(width: u16, height: u16, colors: u16, pixels: &[u8]) -> Result<Vec<u8>, Error> {
    let screen = Screen::new(width, height)?;
    let mut encoder = Encoder::new(screen, &palette(colors))?;
    encoder.frame(pixels, screen.area(), 2)?;
    encoder.finish()
}

#[test]
fn one_pixel_gives_the_smallest_gif() {
    let screen = Screen::new(1, 1).unwrap();
    let mut encoder = Encoder::new(screen, &[[0x12, 0x34, 0x56]]).unwrap();
    encoder.frame(&[0], screen.area(), 0x0102).unwrap();
    let expected = [
        &b"GIF89a"[..],
        // The screen: 1 × 1, with a palette of two colors.
        &[1, 0, 1, 0, 0b1111_0000, 0, 0],
        &[0x12, 0x34, 0x56, 0, 0, 0],
        &[0x21, 0xFF, 11],
        b"NETSCAPE2.0",
        &[3, 1, 0, 0, 0],
        &[0x21, 0xF9, 4, 0b0000_0100, 0x02, 0x01, 0, 0],
        &[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0],
        // The codes 4 (clear), 0 (the pixel) and 5 (end), of 3 bits each.
        &[2, 2, 0b01_000_100, 0b1, 0],
        &[0x3B],
    ]
    .concat();
    assert_eq!(encoder.finish().unwrap(), expected);
}

#[test]
fn an_image_of_one_color_keeps_its_pixels() {
    // Each code but the first and the last is one that the decoder's table does not have yet.
    let pixels = vec![0; 300 * 200];
    let gif = decode(&still(300, 200, 1, &pixels).unwrap());
    assert_eq!((gif.width, gif.height), (300, 200));
    assert!(gif.images[0].pixels == pixels);
    assert!(gif.images[0].clears.is_empty());
}

#[test]
fn a_full_table_of_4096_codes_starts_again() {
    for (last, height) in [(1, 200), (7, 200), (255, 50)] {
        let colors = u16::from(last) + 1;
        let pixels = Random::new().pixels(320 * usize::from(height), last);
        let gif = decode(&still(320, height, colors, &pixels).unwrap());
        let image = &gif.images[0];
        assert!(image.pixels == pixels, "{colors} colors");
        assert!(!image.clears.is_empty(), "{colors} colors");
        // Nothing but a full table is worth starting again.
        assert!(
            image.clears.iter().all(|&codes| codes == 4096),
            "{colors} colors: {:?}",
            image.clears
        );
    }
}

/// An image may end where codes grow by a bit, or where the table is full, and the end code must
/// have the length that a decoder then reads.
#[test]
fn an_image_can_end_at_every_length_of_its_codes() {
    let ends_well = |colors: u16, pixels: &[u8]| {
        let height = pixels.len().try_into().unwrap();
        let mut gif = decode(&still(1, height, colors, pixels).unwrap());
        assert!(gif.images[0].pixels == pixels, "{colors} colors, {height}");
        gif.images.remove(0).clears.len()
    };
    for last in [0, 3] {
        let pixels = Random::new().pixels(700, last);
        for length in 1..=pixels.len() {
            ends_well(u16::from(last) + 1, &pixels[..length]);
        }
    }

    // No two pixels follow each other twice here, so each pixel is a code, and each but the first
    // adds a string: the table of 256 colors and 2 codes is full after 3,839 pixels.
    let mut pixels = vec![0u8];
    for step in (1..=u8::MAX).step_by(2) {
        for _ in 0..=u8::MAX {
            pixels.push(pixels[pixels.len() - 1].wrapping_add(step));
        }
    }
    for full in [512, 1024, 2048, 4096] {
        let length = full - 258 + 1;
        for length in length - 3..=length + 3 {
            let clears = ends_well(256, &pixels[..length]);
            assert_eq!(clears, usize::from(length > 3839), "{length} pixels");
        }
    }
}

#[test]
fn the_palette_is_filled_up_with_black_to_a_power_of_two() {
    let cases = [
        (1, 2, 2),
        (2, 2, 2),
        (3, 4, 2),
        (4, 4, 2),
        (5, 8, 3),
        (8, 8, 3),
        (9, 16, 4),
        (128, 128, 7),
        (129, 256, 8),
        (256, 256, 8),
    ];
    for (colors, size, color_bits) in cases {
        let last = u8::try_from(colors - 1).unwrap();
        let gif = decode(&still(2, 1, colors, &[last, 0]).unwrap());
        let mut expected = palette(colors);
        expected.resize(size, [0; 3]);
        assert_eq!(gif.palette, expected);
        assert_eq!(gif.images[0].color_bits, color_bits, "{colors} colors");
        assert_eq!(gif.images[0].pixels, [last, 0]);
    }
}

/// Frames that change a little at a time, drawn over each other as a viewer does.
#[test]
fn each_frame_draws_its_rectangle_over_the_ones_before() {
    let (width, height) = (60, 40);
    let screen = Screen::new(width, height).unwrap();
    let mut random = Random::new();
    let mut frame = random.pixels(60 * 40, 7);
    let mut encoder = Encoder::new(screen, &palette(8)).unwrap();
    encoder.frame(&frame, screen.area(), 150).unwrap();
    let mut expected = vec![(150, screen.area(), frame.clone())];
    for delay in 2..40 {
        let previous = frame.clone();
        for _ in 0..3 {
            frame[usize::from(random.below(60 * 40))] ^= 1;
        }
        if let Some(area) = screen.changed(&previous, &frame).unwrap() {
            encoder.frame(&frame, area, delay).unwrap();
            expected.push((delay, area, frame.clone()));
        }
    }
    let parts = expected
        .iter()
        .filter(|(_, area, _)| *area != screen.area());
    assert!(parts.count() > 30);

    let gif = decode(&encoder.finish().unwrap());
    assert_eq!((gif.width, gif.height), (width, height));
    assert_eq!(gif.images.len(), expected.len());
    let mut shown = vec![0; 60 * 40];
    for (image, (delay, area, frame)) in gif.images.iter().zip(&expected) {
        assert_eq!((image.delay, image.area), (*delay, *area));
        let rows = image.pixels.chunks(area.width.into());
        for (row, pixels) in (usize::from(area.top)..).zip(rows) {
            let start = row * 60 + usize::from(area.left);
            shown[start..start + pixels.len()].copy_from_slice(pixels);
        }
        assert!(shown == *frame, "after the frame at {area}");
    }
}

#[test]
fn a_rectangle_can_touch_each_side_of_the_largest_screen() {
    let screen = Screen::new(u16::MAX, 2).unwrap();
    let mut encoder = Encoder::new(screen, &palette(2)).unwrap();
    let mut frame = vec![0; 2 * usize::from(u16::MAX)];
    encoder.frame(&frame, screen.area(), u16::MAX).unwrap();
    *frame.last_mut().unwrap() = 1;
    let corner = Rect {
        left: u16::MAX - 1,
        top: 1,
        width: 1,
        height: 1,
    };
    encoder.frame(&frame, corner, 2).unwrap();
    let gif = decode(&encoder.finish().unwrap());
    assert_eq!(gif.images[0].area, screen.area());
    assert_eq!(gif.images[0].delay, u16::MAX);
    assert_eq!(gif.images[1].area, corner);
    assert_eq!(gif.images[1].pixels, [1]);
}

#[test]
fn the_same_frames_give_the_same_bytes() {
    let gif = || {
        let screen = Screen::new(100, 100).unwrap();
        let mut encoder = Encoder::new(screen, &palette(16)).unwrap();
        let mut random = Random::new();
        for delay in 2..5 {
            let frame = random.pixels(100 * 100, 15);
            encoder.frame(&frame, screen.area(), delay).unwrap();
        }
        encoder.finish().unwrap()
    };
    assert!(gif() == gif());
}

#[test]
fn the_changed_rectangle_is_the_smallest_that_holds_every_difference() {
    let screen = Screen::new(7, 5).unwrap();
    let blank = vec![0; 7 * 5];
    let changed = |pixels: &[(u16, u16)]| {
        let mut next = blank.clone();
        for (left, top) in pixels {
            next[usize::from(top * 7 + left)] = 1;
        }
        let area = screen.changed(&blank, &next).unwrap();
        // The order of the two frames does not matter.
        assert_eq!(screen.changed(&next, &blank).unwrap(), area);
        area.map(|area| (area.left, area.top, area.width, area.height))
    };
    assert_eq!(changed(&[]), None);
    assert_eq!(changed(&[(0, 0)]), Some((0, 0, 1, 1)));
    assert_eq!(changed(&[(6, 4)]), Some((6, 4, 1, 1)));
    assert_eq!(changed(&[(2, 1), (4, 1)]), Some((2, 1, 3, 1)));
    // The first and the last column can differ in rows between the first and the last.
    let cross = [(3, 0), (1, 2), (5, 1), (2, 3)];
    assert_eq!(changed(&cross), Some((1, 0, 5, 4)));
    assert_eq!(changed(&[(6, 0), (0, 4)]), Some((0, 0, 7, 5)));
}

#[test]
fn a_screen_or_a_palette_without_a_use_is_an_error() {
    for (width, height) in [(0, 0), (0, 3), (3, 0)] {
        let error = Screen::new(width, height).unwrap_err();
        assert_eq!(error, Error::EmptyScreen { width, height });
    }
    let screen = Screen::new(1, 1).unwrap();
    for colors in [0, 257] {
        let error = Encoder::new(screen, &palette(colors)).unwrap_err();
        assert_eq!(error, Error::PaletteSize(colors.into()));
    }
    let empty = Encoder::new(screen, &palette(2)).unwrap();
    assert_eq!(empty.finish(), Err(Error::NoFrames));
}

#[test]
fn a_frame_that_does_not_fit_is_an_error_and_adds_nothing() {
    let area = |left, top, width, height| Rect {
        left,
        top,
        width,
        height,
    };
    let screen = Screen::new(4, 3).unwrap();
    let whole = screen.area();
    let frame = [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2];
    let mut encoder = Encoder::new(screen, &palette(3)).unwrap();

    // A refused frame does not count as the first one.
    let (color, colors) = (3, 3);
    let error = Error::OutsidePalette { color, colors };
    assert_eq!(encoder.frame(&[color; 12], whole, 2), Err(error));
    assert_eq!(encoder.frame(&frame, whole, 1), Err(Error::ShortDelay(1)));
    for part in [area(0, 0, 4, 2), area(0, 0, 3, 3), area(1, 1, 3, 2)] {
        let error = Error::PartialFirstFrame(part);
        assert_eq!(encoder.frame(&frame, part, 2), Err(error));
    }
    encoder.frame(&frame, whole, 2).unwrap();

    for pixels in [&frame[1..], &[0; 13], &[]] {
        let (expected, found) = (12, pixels.len());
        let error = Error::FrameSize { expected, found };
        assert_eq!(encoder.frame(pixels, whole, 2), Err(error));
        let error = Error::FrameSize { expected, found };
        assert_eq!(screen.changed(&frame, pixels), Err(error));
        let error = Error::FrameSize { expected, found };
        assert_eq!(screen.changed(pixels, &frame), Err(error));
    }
    let outside = [
        area(0, 0, 0, 3),
        area(0, 0, 4, 0),
        area(1, 0, 4, 1),
        area(0, 1, 1, 3),
        area(4, 0, 1, 1),
        area(0, 3, 1, 1),
        area(u16::MAX, 0, 2, 1),
        area(0, u16::MAX, 1, u16::MAX),
    ];
    for area in outside {
        let error = Error::OutsideScreen { area, screen };
        assert_eq!(encoder.frame(&frame, area, 2), Err(error));
    }
    for delay in [0, 1] {
        let error = Error::ShortDelay(delay);
        assert_eq!(encoder.frame(&frame, whole, delay), Err(error));
    }
    // The last pixel has the fault, after others that could have been written. The palette of 3
    // colors is stored as 4, but the fourth is not one of them.
    for color in [3, 4, 255] {
        let mut wrong = frame;
        wrong[11] = color;
        let error = Error::OutsidePalette { color, colors: 3 };
        assert_eq!(encoder.frame(&wrong, whole, 2), Err(error));
    }
    assert_eq!(encoder.finish(), still(4, 3, 3, &frame));
}

#[test]
fn only_the_pixels_of_the_rectangle_count() {
    let screen = Screen::new(3, 2).unwrap();
    let mut encoder = Encoder::new(screen, &palette(2)).unwrap();
    encoder.frame(&[0; 6], screen.area(), 2).unwrap();
    let middle = Rect {
        left: 1,
        top: 0,
        width: 1,
        height: 2,
    };
    encoder.frame(&[9, 1, 9, 9, 0, 9], middle, 2).unwrap();
    let gif = decode(&encoder.finish().unwrap());
    assert_eq!(gif.images[1].area, middle);
    assert_eq!(gif.images[1].pixels, [1, 0]);
}

#[test]
fn an_error_says_what_is_wrong_and_what_would_do() {
    let screen = Screen::new(4, 3).unwrap();
    let area = Rect {
        left: 1,
        top: 2,
        width: 4,
        height: 1,
    };
    let (expected, found) = (12, 11);
    let messages = [
        (
            Error::EmptyScreen {
                width: 0,
                height: 3,
            },
            "a screen of 0 × 3 has no pixels",
        ),
        (
            Error::PaletteSize(257),
            "a palette has 1 to 256 colors, not 257",
        ),
        (
            Error::FrameSize { expected, found },
            "a frame has 11 pixels, but the screen 12",
        ),
        (
            Error::OutsideScreen { area, screen },
            "the rectangle of 4 × 1 at (1, 2) is empty or not wholly on the screen of 4 × 3",
        ),
        (
            Error::PartialFirstFrame(area),
            "the first frame draws only the rectangle of 4 × 1 at (1, 2); it must fill the screen",
        ),
        (
            Error::OutsidePalette {
                color: 8,
                colors: 8,
            },
            "a pixel has color 8, but the last of the palette's 8 is 7",
        ),
        (
            Error::ShortDelay(1),
            "a frame shows for 1 hundredths of a second; the least is 2",
        ),
        (Error::NoFrames, "the GIF has no frames"),
    ];
    for (error, message) in messages {
        assert_eq!(error.to_string(), message);
    }
}
