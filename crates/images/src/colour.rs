use cargohold_contracts::{Result, Value};

use crate::options::invalid;

const NAMES: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32 transparent 00000000";

pub fn parse(colour: &Value) -> Result<[u8; 4]> {
    let parsed = match colour {
        Value::String(text) => parse_text(&text.trim().to_lowercase()),
        Value::Object(channels) => {
            let channel = |name: &str| channels.get(name).and_then(Value::as_f64);
            channel("r")
                .zip(channel("g"))
                .zip(channel("b"))
                .map(|((r, g), b)| {
                    let alpha = channel("alpha").unwrap_or(1.0);
                    [to_byte(r), to_byte(g), to_byte(b), to_byte(alpha * 255.0)]
                })
        }
        _ => None,
    };
    parsed.ok_or_else(|| invalid("background", "object or string", colour))
}

fn parse_text(text: &str) -> Option<[u8; 4]> {
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some(arguments) = text.strip_prefix("rgb") {
        let arguments = arguments.trim_start_matches('a').trim();
        let arguments = arguments.strip_prefix('(')?.strip_suffix(')')?;
        let mut channels = arguments
            .split([',', '/', ' '])
            .filter(|part| !part.is_empty())
            .enumerate()
            .map(|(index, part)| {
                let scale = if index == 3 { 255.0 } else { 1.0 };
                match part.strip_suffix('%') {
                    Some(percent) => Some(percent.parse::<f64>().ok()? * 2.55),
                    None => Some(part.parse::<f64>().ok()? * scale),
                }
            });
        let mut next = || channels.next().flatten().map(to_byte);
        return Some([next()?, next()?, next()?, next().unwrap_or(255)]);
    }
    let mut names = NAMES.split(' ');
    while let Some((name, hex)) = names.next().zip(names.next()) {
        if name == text {
            return parse_hex(hex);
        }
    }
    None
}

fn parse_hex(hex: &str) -> Option<[u8; 4]> {
    let digits = hex
        .chars()
        .map(|digit| digit.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<Vec<_>>>()?;
    let pair = |at: usize| digits[at] * 16 + digits[at + 1];
    Some(match digits.len() {
        3 => [digits[0] * 17, digits[1] * 17, digits[2] * 17, 255],
        4 => [0, 1, 2, 3].map(|at| digits[at] * 17),
        6 => [pair(0), pair(2), pair(4), 255],
        8 => [pair(0), pair(2), pair(4), pair(6)],
        _ => return None,
    })
}

fn to_byte(channel: f64) -> u8 {
    channel.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::parse;

    #[test]
    fn reads_colours() {
        for (text, expected) in [
            (json!("#fff"), [255, 255, 255, 255]),
            (json!("#11223344"), [17, 34, 51, 68]),
            (json!("rgba(1, 2, 3, 0.5)"), [1, 2, 3, 128]),
            (json!("rgb(10% 20% 30%)"), [26, 51, 77, 255]),
            (json!("Tomato"), [255, 99, 71, 255]),
            (json!("transparent"), [0, 0, 0, 0]),
            (json!({"r": 1, "g": 2, "b": 3, "alpha": 0}), [1, 2, 3, 0]),
        ] {
            assert_eq!(parse(&text).unwrap(), expected, "{text}");
        }
        assert!(parse(&json!("rainbow")).is_err());
    }
}
