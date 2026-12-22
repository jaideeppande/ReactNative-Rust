import type { ReactNode, Ref } from 'react';
import { createElement, useState } from 'react';

import type { NativeElement } from './renderer.js';
import type { StyleProp, TextStyle, ViewStyle } from './StyleSheet.js';

export interface PressEvent {
  type: 'press' | 'pressIn' | 'pressOut';
  /** The element that was pressed. */
  target: NativeElement;
  timeStamp: number;
  nativeEvent: {
    /** Relative to the whole surface. */
    pageX: number;
    pageY: number;
    /** Relative to the pressed element. */
    locationX: number;
    locationY: number;
  };
}

export type AccessibilityRole = 'none' | 'button' | 'link' | 'header' | 'image' | 'text';

interface CommonProps {
  ref?: Ref<NativeElement>;
  children?: ReactNode;
  testID?: string;
  accessible?: boolean;
  accessibilityLabel?: string;
  accessibilityHint?: string;
  accessibilityRole?: AccessibilityRole;
}

export interface ViewProps extends CommonProps {
  style?: StyleProp<ViewStyle>;
  pointerEvents?: 'auto' | 'none' | 'box-none' | 'box-only';
}

/** A box that lays out its children with Flexbox. */
export function View(props: ViewProps) {
  return createElement('View', props);
}

export interface TextProps extends CommonProps {
  style?: StyleProp<TextStyle>;
  /** Cuts the text off after this many lines. */
  numberOfLines?: number;
  /** Has no effect on a `Text` inside another `Text` yet. */
  onPress?: (event: PressEvent) => void;
}

/** Text. The only component that can contain strings. */
export function Text(props: TextProps) {
  return createElement('Text', (props.onPress ? { ...props, pressable: true } : props) as object);
}

export interface PressableState {
  pressed: boolean;
}

export interface PressableProps extends Omit<ViewProps, 'children' | 'style'> {
  children?: ReactNode | ((state: PressableState) => ReactNode);
  style?: StyleProp<ViewStyle> | ((state: PressableState) => StyleProp<ViewStyle>);
  disabled?: boolean | null;
  onPress?: (event: PressEvent) => void;
  onPressIn?: (event: PressEvent) => void;
  onPressOut?: (event: PressEvent) => void;
}

/** Reacts to presses on anything inside it. */
export function Pressable(props: PressableProps) {
  const { children, style, disabled, onPressIn, onPressOut, ...rest } = props;
  const [pressed, setPressed] = useState(false);
  // Disabling it mid-press means no `pressOut` will come.
  const state = { pressed: pressed && !disabled };
  if (disabled && pressed) setPressed(false);
  return createElement(
    'View',
    {
      accessible: true,
      ...rest,
      disabled: disabled ? true : undefined,
      pressable: !disabled,
      style: typeof style === 'function' ? style(state) : style,
      onPressIn(event: PressEvent) {
        setPressed(true);
        onPressIn?.(event);
      },
      onPressOut(event: PressEvent) {
        setPressed(false);
        onPressOut?.(event);
      },
    } as object,
    typeof children === 'function' ? children(state) : children,
  );
}
