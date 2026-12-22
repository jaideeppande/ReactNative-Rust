import type { ComponentType } from 'react';
import { createElement } from 'react';

import { onReceive } from './bridge.js';
import { render, unmount } from './renderer.js';

const apps = new Map<string, () => ComponentType<any>>();

onReceive('start', (surface: number, name: string, props: object | null | undefined) => {
  const provider = apps.get(name);
  if (provider === undefined) {
    const known = [...apps.keys()].map((app) => `'${app}'`).join(', ') || 'none';
    throw new Error(`No app is registered as '${name}'. Registered apps: ${known}`);
  }
  render(createElement(provider(), props), surface);
});

onReceive('stop', unmount);

export const AppRegistry = {
  /** Makes a component available to native code as `name`. */
  registerComponent(name: string, provider: () => ComponentType<any>): string {
    apps.set(name, provider);
    return name;
  },
};
