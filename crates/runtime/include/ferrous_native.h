// The C interface of a Ferrous Native app, for hosts written in Swift or C.
//
// Values, props and batches are encoded as described in
// crates/core/src/value.rs. Text is UTF-8 and not null-terminated.
//
// Every function may be called from any thread unless noted otherwise.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FerrousApp FerrousApp;

// What the app needs from the platform. All functions except `release` are
// called on the thread that runs `ferrous_native_run`. Pointers they receive
// are valid only during the call.
typedef struct FerrousHost {
  // Passed to every function below.
  void *context;
  // Show an encoded batch of mount operations. Pass it on to the UI thread.
  void (*mount)(void *context, uint32_t surface, const uint8_t *batch, size_t len);
  // Measure text. A negative `max_width` means unlimited.
  void (*measure_text)(void *context, const uint8_t *content, size_t len,
                       float max_width, float *width, float *height);
  // `level` is 0 debug, 1 info, 2 warning, 3 error.
  void (*log)(void *context, int32_t level, const uint8_t *message, size_t len);
  // The app has an unhandled error.
  void (*error)(void *context, const uint8_t *message, size_t message_len,
                const uint8_t *stack, size_t stack_len);
  // Called once, on any thread, when nothing uses `context` any more.
  void (*release)(void *context);
} FerrousHost;

// Defined by the app's own Rust library, through `export_app!`.
const FerrousApp *ferrous_native_create(FerrousHost host);

// Runs the app until shutdown. Call it once, on a dedicated thread with at
// least FERROUS_NATIVE_STACK_SIZE bytes of stack.
void ferrous_native_run(const FerrousApp *app);
#define FERROUS_NATIVE_STACK_SIZE (8 << 20)

// Makes `ferrous_native_run` return once it has handled everything before.
void ferrous_native_shutdown(const FerrousApp *app);

// Frees the app. No other call may use it afterwards, or still be running.
void ferrous_native_destroy(const FerrousApp *app);

// Runs bytecode built by the matching version of hermesc.
void ferrous_native_load(const FerrousApp *app, const uint8_t *code, size_t len,
                         const uint8_t *url, size_t url_len);

// Sizes are in points. `scale` is physical pixels per point.
void ferrous_native_start_surface(const FerrousApp *app, uint32_t surface,
                                  const uint8_t *name, size_t name_len,
                                  const uint8_t *props, size_t props_len,
                                  float width, float height, float scale);
void ferrous_native_resize_surface(const FerrousApp *app, uint32_t surface,
                                   float width, float height, float scale);
void ferrous_native_stop_surface(const FerrousApp *app, uint32_t surface);

// `phase` is 0 begin, 1 move, 2 end, 3 cancel. Positions are in points,
// relative to the surface.
void ferrous_native_touch(const FerrousApp *app, uint32_t surface, uint32_t touch,
                          int32_t phase, float x, float y);

// Press a widget on behalf of a screen reader or keyboard.
void ferrous_native_activate(const FerrousApp *app, uint32_t surface, uint32_t tag);

#ifdef __cplusplus
}
#endif
