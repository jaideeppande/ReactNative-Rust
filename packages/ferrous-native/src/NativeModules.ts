import { type Data, onReceive } from './bridge.js';

/**
 * The native modules of your app. Add to this with the declarations generated
 * from your Rust code.
 */
export interface NativeModuleTypes {}

interface Call {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

const calls = new Map<number, Call>();
let nextCall = 1;

onReceive('moduleResult', (id: number, ok: boolean, value: unknown) => {
  const call = calls.get(id);
  calls.delete(id);
  if (ok) call?.resolve(value);
  else call?.reject(new Error(String(value)));
});

const modules: Record<string, Record<string, (...args: Data[]) => unknown>> = {};
for (const { name: module, methods } of __ferrous_modules()) {
  const functions: (typeof modules)[string] = (modules[module] = {});
  for (const { name: method, background } of methods) {
    functions[method] = background
      ? (...args) =>
          new Promise((resolve, reject) => {
            const id = nextCall++;
            calls.set(id, { resolve, reject });
            try {
              __ferrous_callModuleInBackground(id, module, method, args);
            } catch (error) {
              calls.delete(id);
              throw error;
            }
          })
      : (...args) => __ferrous_callModule(module, method, args);
  }
}

/** Functions written in Rust. */
export const NativeModules = modules as unknown as NativeModuleTypes;
