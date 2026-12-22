//! Turns a flattened React Native style object into typed layout, box and
//! text styles.
//!
//! Defaults follow React Native, not CSS: columns by default, no shrinking,
//! relative positioning and border-box sizing. Anything unknown or invalid is
//! skipped and reported as a warning, never silently dropped.

use taffy::prelude::*;
use taffy::style::Overflow;

use crate::color;
use crate::value::Value;

/// The result of parsing one style object.
#[derive(Clone, Debug)]
pub struct ParsedStyle {
    /// Input to the layout engine.
    pub layout: Style,
    /// How the box itself is painted.
    pub visual: Visual,
    /// Text attributes. Only used by `Text`.
    pub text: TextStyle,
    /// Problems worth telling the developer about.
    pub warnings: Vec<String>,
}

/// Paint attributes of a box.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visual {
    /// `0xAARRGGBB`.
    pub background_color: Option<u32>,
    /// `0xAARRGGBB`.
    pub border_color: Option<u32>,
    /// Top, right, bottom, left.
    pub border_width: [f32; 4],
    /// Top left, top right, bottom right, bottom left.
    pub border_radius: [f32; 4],
    /// From 0 to 1.
    pub opacity: Option<f32>,
    /// `overflow: hidden`.
    pub clip: bool,
    /// Stacking order among siblings.
    pub z_index: i32,
    /// `display: none`.
    pub hidden: bool,
}

/// Text attributes. `None` means inherited from the enclosing `Text`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// `0xAARRGGBB`.
    pub color: Option<u32>,
    /// In density-independent pixels.
    pub font_size: Option<f32>,
    /// From 100 to 900.
    pub font_weight: Option<u16>,
    /// `fontStyle: italic`.
    pub italic: Option<bool>,
    /// A platform font name.
    pub font_family: Option<String>,
    /// In density-independent pixels.
    pub line_height: Option<f32>,
    /// In density-independent pixels.
    pub letter_spacing: Option<f32>,
    /// `textDecorationLine` contains `underline`.
    pub underline: Option<bool>,
    /// `textDecorationLine` contains `line-through`.
    pub strike: Option<bool>,
    /// `left`, `right`, `center` or `justify`. Applies to a whole paragraph.
    pub align: Option<&'static str>,
}

impl TextStyle {
    /// Fills everything unset here from `parent`.
    pub fn inherit(&self, parent: &TextStyle) -> TextStyle {
        TextStyle {
            color: self.color.or(parent.color),
            font_size: self.font_size.or(parent.font_size),
            font_weight: self.font_weight.or(parent.font_weight),
            italic: self.italic.or(parent.italic),
            font_family: self.font_family.clone().or_else(|| parent.font_family.clone()),
            line_height: self.line_height.or(parent.line_height),
            letter_spacing: self.letter_spacing.or(parent.letter_spacing),
            underline: self.underline.or(parent.underline),
            strike: self.strike.or(parent.strike),
            align: self.align.or(parent.align),
        }
    }
}

/// The layout style every node starts from.
pub fn default_layout() -> Style {
    Style {
        display: Display::Flex,
        position: Position::Relative,
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        align_content: AlignContent::FLEX_START,
        // CSS gives flex items a content-based minimum size. React Native
        // does not.
        min_size: Size {
            width: LengthPercentageAuto::length(0.0),
            height: LengthPercentageAuto::length(0.0),
        },
        ..Style::DEFAULT
    }
}

/// Parses a flattened style object. Nullish means no style.
pub fn parse(style: &Value) -> ParsedStyle {
    let mut parser = Parser {
        out: ParsedStyle {
            layout: default_layout(),
            visual: Visual::default(),
            text: TextStyle::default(),
            warnings: Vec::new(),
        },
        margin: Edges::default(),
        padding: Edges::default(),
        inset: Edges::default(),
        border_width: Edges::default(),
        border_radius: Edges::default(),
        flex: None,
        flex_grow: None,
        flex_shrink: None,
        flex_basis: None,
    };
    match style {
        Value::Object(entries) => {
            for (key, value) in entries {
                // `{color: undefined}` means the same as leaving it out.
                if !value.is_nullish() && parser.property(key, value).is_none() {
                    parser.out.warnings.push(format!(
                        "invalid value for style property `{key}`: {}",
                        describe(value)
                    ));
                }
            }
        }
        value if value.is_nullish() => {}
        value => {
            parser.out.warnings.push(format!("`style` must be an object, got {}", describe(value)))
        }
    }
    parser.finish()
}

/// Four edges plus their shorthands. The most specific one wins, whatever
/// order they were written in.
struct Edges<T> {
    all: Option<T>,
    horizontal: Option<T>,
    vertical: Option<T>,
    /// Top, right, bottom, left (or the four corners, clockwise).
    sides: [Option<T>; 4],
}

impl<T> Default for Edges<T> {
    fn default() -> Self {
        Edges { all: None, horizontal: None, vertical: None, sides: [None, None, None, None] }
    }
}

impl<T: Copy> Edges<T> {
    fn resolve(&self, default: T) -> [T; 4] {
        let vertical = self.vertical.or(self.all);
        let horizontal = self.horizontal.or(self.all);
        let shorthand = [vertical, horizontal, vertical, horizontal];
        std::array::from_fn(|i| self.sides[i].or(shorthand[i]).unwrap_or(default))
    }

    /// Finds the slot for what follows the property's prefix, such as
    /// `Horizontal` in `marginHorizontal`.
    fn slot(&mut self, suffix: &str) -> Option<&mut Option<T>> {
        Some(match suffix {
            "" => &mut self.all,
            "Horizontal" => &mut self.horizontal,
            "Vertical" => &mut self.vertical,
            "Top" => &mut self.sides[0],
            // Right-to-left layout is not supported yet, so start is left.
            "Right" | "End" => &mut self.sides[1],
            "Bottom" => &mut self.sides[2],
            "Left" | "Start" => &mut self.sides[3],
            _ => return None,
        })
    }
}

struct Parser {
    out: ParsedStyle,
    margin: Edges<LengthPercentageAuto>,
    padding: Edges<LengthPercentage>,
    inset: Edges<LengthPercentageAuto>,
    border_width: Edges<f32>,
    border_radius: Edges<f32>,
    flex: Option<f32>,
    flex_grow: Option<f32>,
    flex_shrink: Option<f32>,
    flex_basis: Option<Dimension>,
}

impl Parser {
    /// Applies one property. `None` means the value is not valid for it.
    fn property(&mut self, key: &str, value: &Value) -> Option<()> {
        let layout = &mut self.out.layout;
        let visual = &mut self.out.visual;
        let text = &mut self.out.text;
        match key {
            "width" => layout.size.width = dimension(value)?,
            "height" => layout.size.height = dimension(value)?,
            "minWidth" => layout.min_size.width = length_auto(value)?,
            "minHeight" => layout.min_size.height = length_auto(value)?,
            "maxWidth" => layout.max_size.width = length_auto(value)?,
            "maxHeight" => layout.max_size.height = length_auto(value)?,
            "aspectRatio" => {
                layout.aspect_ratio = Some(aspect_ratio(value)?);
            }

            "flex" => self.flex = Some(number(value)?),
            "flexGrow" => self.flex_grow = Some(non_negative(value)?),
            "flexShrink" => self.flex_shrink = Some(non_negative(value)?),
            "flexBasis" => self.flex_basis = Some(dimension(value)?),
            "flexDirection" => {
                layout.flex_direction = match value.as_str()? {
                    "row" => FlexDirection::Row,
                    "column" => FlexDirection::Column,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => return None,
                }
            }
            "flexWrap" => {
                layout.flex_wrap = match value.as_str()? {
                    "nowrap" => FlexWrap::NoWrap,
                    "wrap" => FlexWrap::Wrap,
                    "wrap-reverse" => FlexWrap::WrapReverse,
                    _ => return None,
                }
            }
            "justifyContent" => layout.justify_content = align_content(value)?,
            "alignContent" => layout.align_content = align_content(value)?,
            "alignItems" => layout.align_items = align_items(value)?,
            "alignSelf" => {
                layout.align_self = match value.as_str()? {
                    "auto" => None,
                    _ => Some(align_items(value)?),
                }
            }
            "gap" => {
                let gap = length(value)?;
                layout.gap = Size { width: gap, height: gap };
            }
            "rowGap" => layout.gap.height = length(value)?,
            "columnGap" => layout.gap.width = length(value)?,

            "position" => {
                layout.position = match value.as_str()? {
                    "relative" => Position::Relative,
                    "absolute" => Position::Absolute,
                    _ => return None,
                }
            }
            "top" => self.inset.sides[0] = Some(length_auto(value)?),
            "right" | "end" => self.inset.sides[1] = Some(length_auto(value)?),
            "bottom" => self.inset.sides[2] = Some(length_auto(value)?),
            "left" | "start" => self.inset.sides[3] = Some(length_auto(value)?),
            "inset" => self.inset.all = Some(length_auto(value)?),

            "display" => {
                visual.hidden = match value.as_str()? {
                    "flex" => false,
                    "none" => true,
                    _ => return None,
                };
            }
            "overflow" => {
                visual.clip = match value.as_str()? {
                    "visible" => false,
                    "hidden" => true,
                    _ => return None,
                };
            }
            "zIndex" => visual.z_index = number(value)? as i32,
            "opacity" => visual.opacity = Some(number(value)?.clamp(0.0, 1.0)),
            "backgroundColor" => visual.background_color = Some(color(value)?),
            "borderColor" => visual.border_color = Some(color(value)?),

            "color" => text.color = Some(color(value)?),
            "fontSize" => text.font_size = Some(non_negative(value)?),
            "fontWeight" => text.font_weight = Some(font_weight(value)?),
            "fontStyle" => {
                text.italic = Some(match value.as_str()? {
                    "normal" => false,
                    "italic" => true,
                    _ => return None,
                })
            }
            "fontFamily" => text.font_family = Some(value.as_str()?.to_owned()),
            "lineHeight" => text.line_height = Some(non_negative(value)?),
            "letterSpacing" => text.letter_spacing = Some(number(value)?),
            "textAlign" => {
                text.align = match value.as_str()? {
                    "auto" => None,
                    "left" => Some("left"),
                    "right" => Some("right"),
                    "center" => Some("center"),
                    "justify" => Some("justify"),
                    _ => return None,
                }
            }
            "textDecorationLine" => {
                let line = value.as_str()?;
                if !["none", "underline", "line-through", "underline line-through"].contains(&line)
                {
                    return None;
                }
                text.underline = Some(line.contains("underline"));
                text.strike = Some(line.contains("line-through"));
            }

            _ => return self.edge_property(key, value),
        }
        Some(())
    }

    /// Handles the `margin*`, `padding*` and `border*` families.
    fn edge_property(&mut self, key: &str, value: &Value) -> Option<()> {
        if let Some(slot) = key.strip_prefix("margin").and_then(|s| self.margin.slot(s)) {
            *slot = Some(length_auto(value)?);
        } else if let Some(slot) = key.strip_prefix("padding").and_then(|s| self.padding.slot(s)) {
            *slot = Some(length(value)?);
        } else if let Some(slot) = key
            .strip_prefix("border")
            .and_then(|s| s.strip_suffix("Width"))
            .and_then(|s| self.border_width.slot(s))
        {
            *slot = Some(non_negative(value)?);
        } else if let Some(corner) =
            key.strip_prefix("border").and_then(|s| s.strip_suffix("Radius"))
        {
            let slot = match corner {
                "" => &mut self.border_radius.all,
                "TopLeft" => &mut self.border_radius.sides[0],
                "TopRight" => &mut self.border_radius.sides[1],
                "BottomRight" => &mut self.border_radius.sides[2],
                "BottomLeft" => &mut self.border_radius.sides[3],
                _ => return self.unsupported(key),
            };
            *slot = Some(non_negative(value)?);
        } else {
            return self.unsupported(key);
        }
        Some(())
    }

    fn unsupported(&mut self, key: &str) -> Option<()> {
        self.out.warnings.push(format!("style property `{key}` is not supported"));
        Some(())
    }

    fn finish(mut self) -> ParsedStyle {
        let layout = &mut self.out.layout;
        let visual = &mut self.out.visual;

        // `flex` is a shorthand whose meaning depends on its sign.
        let (grow, shrink, basis) = match self.flex {
            Some(flex) if flex > 0.0 => (flex, 1.0, Dimension::length(0.0)),
            Some(flex) if flex < 0.0 => (0.0, -flex, Dimension::auto()),
            _ => (0.0, 0.0, Dimension::auto()),
        };
        layout.flex_grow = self.flex_grow.unwrap_or(grow);
        layout.flex_shrink = self.flex_shrink.unwrap_or(shrink);
        layout.flex_basis = self.flex_basis.unwrap_or(basis);

        layout.margin = rect(self.margin.resolve(LengthPercentageAuto::length(0.0)));
        layout.padding = rect(self.padding.resolve(LengthPercentage::length(0.0)));
        layout.inset = rect(self.inset.resolve(LengthPercentageAuto::auto()));
        visual.border_width = self.border_width.resolve(0.0);
        layout.border = rect(visual.border_width.map(LengthPercentage::length));
        visual.border_radius = self.border_radius.resolve(0.0);

        if visual.hidden {
            layout.display = Display::None;
        }
        if visual.clip {
            layout.overflow = taffy::Point { x: Overflow::Hidden, y: Overflow::Hidden };
        }
        self.out
    }
}

fn rect<T: Copy>([top, right, bottom, left]: [T; 4]) -> Rect<T> {
    Rect { left, right, top, bottom }
}

fn describe(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.type_name().to_owned(),
    }
}

fn number(value: &Value) -> Option<f32> {
    value.as_f64().map(|n| n as f32).filter(|n| n.is_finite())
}

fn non_negative(value: &Value) -> Option<f32> {
    number(value).filter(|n| *n >= 0.0)
}

fn percent(value: &Value) -> Option<f32> {
    let n: f32 = value.as_str()?.strip_suffix('%')?.trim().parse().ok()?;
    n.is_finite().then_some(n / 100.0)
}

fn length(value: &Value) -> Option<LengthPercentage> {
    non_negative(value)
        .map(LengthPercentage::length)
        .or_else(|| percent(value).map(LengthPercentage::percent))
}

fn length_auto(value: &Value) -> Option<LengthPercentageAuto> {
    if value.as_str() == Some("auto") {
        return Some(LengthPercentageAuto::auto());
    }
    number(value)
        .map(LengthPercentageAuto::length)
        .or_else(|| percent(value).map(LengthPercentageAuto::percent))
}

fn dimension(value: &Value) -> Option<Dimension> {
    if value.as_str() == Some("auto") {
        return Some(Dimension::auto());
    }
    non_negative(value).map(Dimension::length).or_else(|| percent(value).map(Dimension::percent))
}

fn aspect_ratio(value: &Value) -> Option<f32> {
    let ratio = match value {
        Value::String(s) => match s.split_once('/') {
            Some((w, h)) => w.trim().parse::<f32>().ok()? / h.trim().parse::<f32>().ok()?,
            None => s.trim().parse().ok()?,
        },
        _ => number(value)?,
    };
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}

fn color(value: &Value) -> Option<u32> {
    value.as_str().and_then(color::parse)
}

fn font_weight(value: &Value) -> Option<u16> {
    let weight = match value {
        Value::Number(n) => *n,
        _ => match value.as_str()? {
            "normal" => 400.0,
            "bold" => 700.0,
            s => s.parse().ok()?,
        },
    };
    (100.0..=900.0).contains(&weight).then_some(weight as u16)
}

fn align_items(value: &Value) -> Option<AlignItems> {
    Some(match value.as_str()? {
        "stretch" => AlignItems::STRETCH,
        "flex-start" => AlignItems::FLEX_START,
        "flex-end" => AlignItems::FLEX_END,
        "center" => AlignItems::CENTER,
        "baseline" => AlignItems::BASELINE,
        _ => return None,
    })
}

fn align_content(value: &Value) -> Option<AlignContent> {
    Some(match value.as_str()? {
        "stretch" => AlignContent::STRETCH,
        "flex-start" => AlignContent::FLEX_START,
        "flex-end" => AlignContent::FLEX_END,
        "center" => AlignContent::CENTER,
        "space-between" => AlignContent::SPACE_BETWEEN,
        "space-around" => AlignContent::SPACE_AROUND,
        "space-evenly" => AlignContent::SPACE_EVENLY,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style<const N: usize>(entries: [(&str, Value); N]) -> ParsedStyle {
        parse(&Value::object(entries))
    }

    #[test]
    fn specific_edges_beat_shorthands_in_any_order() {
        let parsed =
            style([("marginLeft", 1.into()), ("marginHorizontal", 2.into()), ("margin", 3.into())]);
        let len = LengthPercentageAuto::length;
        assert_eq!(
            parsed.layout.margin,
            Rect { left: len(1.0), right: len(2.0), top: len(3.0), bottom: len(3.0) }
        );
    }

    #[test]
    fn flex_shorthand() {
        let of = |s: ParsedStyle| (s.layout.flex_grow, s.layout.flex_shrink, s.layout.flex_basis);
        assert_eq!(of(style([("flex", 2.into())])), (2.0, 1.0, Dimension::length(0.0)));
        assert_eq!(of(style([("flex", (-1).into())])), (0.0, 1.0, Dimension::auto()));
        assert_eq!(of(style([("flex", 0.into())])), (0.0, 0.0, Dimension::auto()));
        assert_eq!(
            of(style([("flexGrow", 5.into()), ("flex", 1.into())])),
            (5.0, 1.0, Dimension::length(0.0))
        );
    }

    #[test]
    fn problems_become_warnings() {
        let parsed = style([
            ("width", "wide".into()),
            ("transform", Value::Array(vec![])),
            ("color", "blurple".into()),
            ("borderTopStuffWidth", 1.into()),
            ("height", Value::Undefined),
        ]);
        assert_eq!(
            parsed.warnings,
            [
                "invalid value for style property `width`: \"wide\"",
                "style property `transform` is not supported",
                "invalid value for style property `color`: \"blurple\"",
                "style property `borderTopStuffWidth` is not supported",
            ]
        );
    }

    #[test]
    fn borders_affect_layout_and_paint() {
        let parsed = style([("borderWidth", 2.into()), ("borderTopWidth", 4.into())]);
        assert_eq!(parsed.visual.border_width, [4.0, 2.0, 2.0, 2.0]);
        assert_eq!(parsed.layout.border.top, LengthPercentage::length(4.0));
    }

    #[test]
    fn text_inherits_only_what_is_unset() {
        let parent = style([("color", "red".into()), ("fontSize", 20.into())]).text;
        let child = style([("fontSize", 10.into())]).text.inherit(&parent);
        assert_eq!((child.color, child.font_size), (Some(0xffff0000), Some(10.0)));
    }

    #[test]
    fn non_finite_numbers_are_rejected() {
        assert_eq!(style([("width", f64::NAN.into())]).warnings.len(), 1);
        assert_eq!(style([("width", "NaN%".into())]).warnings.len(), 1);
    }
}
