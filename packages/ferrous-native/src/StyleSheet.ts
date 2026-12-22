type Falsy = undefined | null | false | '' | 0;
type Length = number | `${number}%`;
type LengthOrAuto = Length | 'auto';

type Edges<Name extends string, Suffix extends string, Value> = {
  [Key in
    | `${Name}${Suffix}`
    | `${Name}Top${Suffix}`
    | `${Name}Right${Suffix}`
    | `${Name}Bottom${Suffix}`
    | `${Name}Left${Suffix}`
    | `${Name}Start${Suffix}`
    | `${Name}End${Suffix}`
    | `${Name}Horizontal${Suffix}`
    | `${Name}Vertical${Suffix}`]?: Value;
};

/** Styles that every component accepts. Mirrors crates/core/src/style.rs. */
export interface ViewStyle
  extends Edges<'margin', '', LengthOrAuto>,
    Edges<'padding', '', Length>,
    Omit<Edges<'border', 'Width', number>, 'borderHorizontalWidth' | 'borderVerticalWidth'> {
  width?: LengthOrAuto;
  height?: LengthOrAuto;
  minWidth?: LengthOrAuto;
  minHeight?: LengthOrAuto;
  maxWidth?: LengthOrAuto;
  maxHeight?: LengthOrAuto;
  aspectRatio?: number | string;

  flex?: number;
  flexGrow?: number;
  flexShrink?: number;
  flexBasis?: LengthOrAuto;
  flexDirection?: 'row' | 'column' | 'row-reverse' | 'column-reverse';
  flexWrap?: 'wrap' | 'nowrap' | 'wrap-reverse';
  justifyContent?:
    | 'flex-start'
    | 'flex-end'
    | 'center'
    | 'space-between'
    | 'space-around'
    | 'space-evenly';
  alignItems?: 'flex-start' | 'flex-end' | 'center' | 'stretch' | 'baseline';
  alignSelf?: 'auto' | 'flex-start' | 'flex-end' | 'center' | 'stretch' | 'baseline';
  alignContent?:
    | 'flex-start'
    | 'flex-end'
    | 'center'
    | 'stretch'
    | 'space-between'
    | 'space-around'
    | 'space-evenly';
  gap?: Length;
  rowGap?: Length;
  columnGap?: Length;

  position?: 'relative' | 'absolute';
  top?: LengthOrAuto;
  right?: LengthOrAuto;
  bottom?: LengthOrAuto;
  left?: LengthOrAuto;
  start?: LengthOrAuto;
  end?: LengthOrAuto;
  inset?: LengthOrAuto;
  zIndex?: number;

  display?: 'flex' | 'none';
  overflow?: 'visible' | 'hidden';
  opacity?: number;
  backgroundColor?: string;
  borderColor?: string;
  borderRadius?: number;
  borderTopLeftRadius?: number;
  borderTopRightRadius?: number;
  borderBottomLeftRadius?: number;
  borderBottomRightRadius?: number;
}

/** Styles that `Text` accepts. */
export interface TextStyle extends ViewStyle {
  color?: string;
  fontFamily?: string;
  fontSize?: number;
  fontStyle?: 'normal' | 'italic';
  fontWeight?:
    | 'normal'
    | 'bold'
    | 100 | 200 | 300 | 400 | 500 | 600 | 700 | 800 | 900
    | '100' | '200' | '300' | '400' | '500' | '600' | '700' | '800' | '900';
  letterSpacing?: number;
  lineHeight?: number;
  textAlign?: 'auto' | 'left' | 'right' | 'center' | 'justify';
  textDecorationLine?: 'none' | 'underline' | 'line-through' | 'underline line-through';
}

/** A style, or a nested list of styles in which later ones win. */
export type StyleProp<Style> = Style | Falsy | readonly StyleProp<Style>[];

function flatten<Style extends object>(style: StyleProp<Style>): Style {
  if (!style) return {} as Style;
  if (!Array.isArray(style)) return style as Style;
  return Object.assign({}, ...style.map((item) => flatten(item)));
}

export const StyleSheet = {
  /** Returns the styles unchanged. Exists for type checking. */
  create<Styles extends Record<string, ViewStyle | TextStyle>>(
    styles: Styles & Record<string, ViewStyle | TextStyle>,
  ): Styles {
    return styles;
  },
  /** Merges nested styles into one object. */
  flatten,
};
