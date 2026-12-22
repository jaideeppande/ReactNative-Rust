// The whole C interface between Rust and Hermes.
//
// Only encoded values (see crates/core/src/value.rs) cross it. Rust never
// holds a reference to a JavaScript object, so there are no lifetimes to get
// wrong. No C++ exception leaves the shim, and no Rust panic enters it.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FnhRuntime FnhRuntime;
// Receives bytes. Always owned by the side that passes it.
typedef struct FnhSink FnhSink;

typedef enum FnhStatus {
  // The sink holds the result, if there is one.
  FNH_OK = 0,
  // JavaScript threw. The sink holds {message, stack}.
  FNH_JS_ERROR = 1,
} FnhStatus;

// Called when JavaScript calls host function `id`. `args` is an encoded array.
// Writes the encoded result to `out`, or an encoded string, to be thrown as an
// Error, if it returns FNH_JS_ERROR.
typedef FnhStatus (*FnhHostCall)(void *context, uint32_t id, const uint8_t *args,
                                 size_t len, FnhSink *out);

// Returns null on failure. `context` must outlive the runtime.
FnhRuntime *fnh_runtime_new(void *context, FnhHostCall host_call,
                            uint32_t max_heap_bytes);
void fnh_runtime_free(FnhRuntime *runtime);

// Defines global function `name`, which calls back with `id`.
FnhStatus fnh_define(FnhRuntime *runtime, const uint8_t *name, size_t name_len,
                     uint32_t id, FnhSink *out);
// Runs source code or bytecode. The code is copied.
FnhStatus fnh_evaluate(FnhRuntime *runtime, const uint8_t *code, size_t len,
                       const uint8_t *url, size_t url_len, FnhSink *out);
// Calls global function `name` with an encoded array of arguments.
FnhStatus fnh_call(FnhRuntime *runtime, const uint8_t *name, size_t name_len,
                   const uint8_t *args, size_t len, FnhSink *out);
FnhStatus fnh_drain_microtasks(FnhRuntime *runtime, FnhSink *out);

FnhSink *fnh_sink_new(void);
void fnh_sink_free(FnhSink *sink);
// Replaces the contents.
void fnh_sink_write(FnhSink *sink, const uint8_t *data, size_t len);
const uint8_t *fnh_sink_data(const FnhSink *sink, size_t *len);

#ifdef __cplusplus
}
#endif
