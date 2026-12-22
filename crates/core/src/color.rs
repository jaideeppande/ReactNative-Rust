//! CSS color parsing, matching the formats React Native accepts.

/// Parses a color into `0xAARRGGBB`. Returns `None` if it is not a color.
///
/// Accepts `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`,
/// `transparent` and the named CSS colors.
///
/// ```
/// use ferrous_native_core::color::parse;
/// assert_eq!(parse("#f00"), Some(0xffff0000));
/// assert_eq!(parse("rgba(0, 0, 255, 0.5)"), Some(0x800000ff));
/// ```
pub fn parse(input: &str) -> Option<u32> {
    let input = input.trim();
    if let Some(hex) = input.strip_prefix('#') {
        return parse_hex(hex);
    }
    let lower = input.to_ascii_lowercase();
    if lower == "transparent" {
        return Some(0);
    }
    if let Some(args) = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb(")) {
        return parse_rgb(args.strip_suffix(')')?);
    }
    NAMED
        .binary_search_by_key(&lower.as_str(), |(name, _)| name)
        .ok()
        .map(|i| 0xff00_0000 | NAMED[i].1)
}

fn parse_hex(hex: &str) -> Option<u32> {
    // `from_str_radix` accepts a leading sign, which a color must not have.
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    // Doubles each hex digit: 0xabc -> 0xaabbcc.
    let widen = |n: u32, digits: u32| {
        (0..digits).rev().fold(0, |acc, i| (acc << 8) | (((n >> (i * 4)) & 0xf) * 0x11))
    };
    match hex.len() {
        3 => Some(0xff00_0000 | widen(n, 3)),
        4 => Some(widen(n, 4).rotate_right(8)),
        6 => Some(0xff00_0000 | n),
        8 => Some(n.rotate_right(8)),
        _ => None,
    }
}

fn parse_rgb(args: &str) -> Option<u32> {
    let parts: Vec<&str> = args.split([',', '/', ' ']).filter(|part| !part.is_empty()).collect();
    let (rgb, alpha) = match parts.as_slice() {
        [r, g, b] => ([r, g, b], 1.0),
        [r, g, b, a] => ([r, g, b], parse_fraction(a)?),
        _ => return None,
    };
    let mut color = (alpha * 255.0).round() as u32;
    for part in rgb {
        let channel = match part.strip_suffix('%') {
            Some(percent) => number(percent)? * 2.55,
            None => number(part)?,
        };
        color = (color << 8) | channel.clamp(0.0, 255.0).round() as u32;
    }
    Some(color)
}

fn parse_fraction(part: &str) -> Option<f32> {
    let n = match part.strip_suffix('%') {
        Some(percent) => number(percent)? / 100.0,
        None => number(part)?,
    };
    Some(n.clamp(0.0, 1.0))
}

fn number(s: &str) -> Option<f32> {
    s.parse().ok().filter(|n: &f32| n.is_finite())
}

/// Sorted by name for binary search. Includes `burntsienna`, which React
/// Native accepts although CSS does not.
#[rustfmt::skip]
const NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("burntsienna", 0xea7e5d),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_forms() {
        assert_eq!(parse("#1a2"), Some(0xff11aa22));
        assert_eq!(parse("#1a28"), Some(0x8811aa22));
        assert_eq!(parse("#102030"), Some(0xff102030));
        assert_eq!(parse("#10203040"), Some(0x40102030));
    }

    #[test]
    fn functions() {
        assert_eq!(parse("rgb(1, 2, 3)"), Some(0xff010203));
        assert_eq!(parse("rgb(1 2 3 / 50%)"), Some(0x80010203));
        assert_eq!(parse("RGBA(300,-5,0,2)"), Some(0xffff0000));
        assert_eq!(parse("rgb(100%, 0%, 0%)"), Some(0xffff0000));
    }

    #[test]
    fn names() {
        assert!(NAMED.is_sorted_by_key(|(name, _)| *name));
        assert_eq!(parse(" RebeccaPurple "), Some(0xff663399));
        assert_eq!(parse("transparent"), Some(0));
    }

    #[test]
    fn rejects_everything_else() {
        for bad in [
            "",
            "#",
            "#12",
            "#12345",
            "#+12",
            "#ggg",
            "#\u{e9}a",
            "rgb()",
            "rgb(1,2)",
            "rgb(1,2,3",
            "rgb(a,b,c)",
            "rgb(nan,0,0)",
            "notacolor",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
