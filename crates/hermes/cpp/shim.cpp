#include "shim.h"

#include <hermes/hermes.h>
#include <jsi/jsi.h>

#include <cstring>
#include <memory>
#include <string>
#include <vector>

namespace jsi = facebook::jsi;

struct FnhSink {
  std::vector<uint8_t> bytes;
};

struct FnhRuntime {
  std::unique_ptr<facebook::hermes::HermesRuntime> js;
  void *context;
  FnhHostCall host_call;
};

namespace {

// Must equal MAX_DEPTH in value.rs.
constexpr int kMaxDepth = 64;

enum Tag : uint8_t {
  kUndefined, kNull, kFalse, kTrue, kNumber, kString, kArray, kObject,
};

// All supported targets are little-endian, like the format.
static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "little-endian only");

class Encoder {
 public:
  Encoder(jsi::Runtime &rt, std::vector<uint8_t> &out) : rt_(rt), out_(out) {}

  void length(size_t n) {
    if (n > UINT32_MAX) throw jsi::JSError(rt_, "value is too large");
    uint32_t len = static_cast<uint32_t>(n);
    raw(&len, sizeof len);
  }

  void value(const jsi::Value &v, int depth) {
    if (depth > kMaxDepth) {
      throw jsi::JSError(rt_, "value is nested too deeply or contains itself");
    }
    if (v.isUndefined()) {
      out_.push_back(kUndefined);
    } else if (v.isNull()) {
      out_.push_back(kNull);
    } else if (v.isBool()) {
      out_.push_back(v.getBool() ? kTrue : kFalse);
    } else if (v.isNumber()) {
      out_.push_back(kNumber);
      double n = v.getNumber();
      raw(&n, sizeof n);
    } else if (v.isString()) {
      out_.push_back(kString);
      string(v.getString(rt_));
    } else if (v.isObject()) {
      object(v.getObject(rt_), depth);
    } else {
      throw jsi::JSError(rt_, "symbols and bigints cannot be sent to native code");
    }
  }

 private:
  void raw(const void *data, size_t len) {
    auto *p = static_cast<const uint8_t *>(data);
    out_.insert(out_.end(), p, p + len);
  }

  void string(const jsi::String &s) {
    std::string utf8 = s.utf8(rt_);
    length(utf8.size());
    raw(utf8.data(), utf8.size());
  }

  void object(const jsi::Object &o, int depth) {
    if (o.isFunction(rt_)) {
      throw jsi::JSError(rt_, "functions cannot be sent to native code");
    }
    if (o.isArray(rt_)) {
      jsi::Array array = o.getArray(rt_);
      size_t size = array.size(rt_);
      out_.push_back(kArray);
      length(size);
      for (size_t i = 0; i < size; i++) {
        // A getter may have shortened the array. Then this throws, or reads
        // undefined, but the count stays right either way.
        value(array.getValueAtIndex(rt_, i), depth + 1);
      }
      return;
    }
    jsi::Array names = o.getPropertyNames(rt_);
    size_t size = names.size(rt_);
    out_.push_back(kObject);
    length(size);
    for (size_t i = 0; i < size; i++) {
      jsi::String name = names.getValueAtIndex(rt_, i).toString(rt_);
      string(name);
      value(o.getProperty(rt_, name), depth + 1);
    }
  }

  jsi::Runtime &rt_;
  std::vector<uint8_t> &out_;
};

// Input always comes from our own Rust encoder, but is checked all the same.
class Decoder {
 public:
  Decoder(jsi::Runtime &rt, const uint8_t *data, size_t len)
      : rt_(rt), at_(data), end_(data + len) {}

  uint8_t tag() { return *take(1); }

  uint32_t length() {
    uint32_t n;
    std::memcpy(&n, take(sizeof n), sizeof n);
    return n;
  }

  jsi::Value value(int depth = 0) {
    if (depth > kMaxDepth) throw jsi::JSError(rt_, "native value is nested too deeply");
    switch (tag()) {
      case kUndefined: return jsi::Value::undefined();
      case kNull: return jsi::Value::null();
      case kFalse: return jsi::Value(false);
      case kTrue: return jsi::Value(true);
      case kNumber: {
        double n;
        std::memcpy(&n, take(sizeof n), sizeof n);
        return jsi::Value(n);
      }
      case kString: {
        uint32_t len = length();
        return jsi::String::createFromUtf8(rt_, take(len), len);
      }
      case kArray: {
        uint32_t count = length();
        if (count > static_cast<size_t>(end_ - at_)) truncated();
        jsi::Array array(rt_, count);
        for (uint32_t i = 0; i < count; i++) {
          array.setValueAtIndex(rt_, i, value(depth + 1));
        }
        return jsi::Value(rt_, array);
      }
      case kObject: {
        jsi::Object object(rt_);
        for (uint32_t left = length(); left > 0; left--) {
          uint32_t len = length();
          auto name = jsi::PropNameID::forUtf8(rt_, take(len), len);
          object.setProperty(rt_, name, value(depth + 1));
        }
        return jsi::Value(rt_, object);
      }
      default: throw jsi::JSError(rt_, "native value has an unknown tag");
    }
  }

 private:
  const uint8_t *take(size_t len) {
    if (len > static_cast<size_t>(end_ - at_)) truncated();
    const uint8_t *start = at_;
    at_ += len;
    return start;
  }

  [[noreturn]] void truncated() { throw jsi::JSError(rt_, "native value is truncated"); }

  jsi::Runtime &rt_;
  const uint8_t *at_;
  const uint8_t *end_;
};

void put(std::vector<uint8_t> &out, const std::string &s) {
  uint32_t len = static_cast<uint32_t>(s.size());
  auto *p = reinterpret_cast<const uint8_t *>(&len);
  out.insert(out.end(), p, p + sizeof len);
  out.insert(out.end(), s.begin(), s.end());
}

FnhStatus fail(FnhSink *out, const std::string &message, const std::string &stack) {
  out->bytes.assign({kObject, 2, 0, 0, 0});
  put(out->bytes, "message");
  out->bytes.push_back(kString);
  put(out->bytes, message);
  put(out->bytes, "stack");
  out->bytes.push_back(kString);
  put(out->bytes, stack);
  return FNH_JS_ERROR;
}

// Runs `body` and turns every exception into a status.
template <typename Body>
FnhStatus guarded(FnhSink *out, Body body) noexcept {
  out->bytes.clear();
  try {
    body();
    return FNH_OK;
  } catch (const jsi::JSError &e) {
    return fail(out, e.getMessage(), e.getStack());
  } catch (const std::exception &e) {
    return fail(out, e.what(), "");
  } catch (...) {
    return fail(out, "unknown C++ exception", "");
  }
}

std::string text(const uint8_t *data, size_t len) {
  return std::string(reinterpret_cast<const char *>(data), len);
}

jsi::Value call_host(FnhRuntime *self, uint32_t id, jsi::Runtime &rt,
                     const jsi::Value *args, size_t count) {
  std::vector<uint8_t> encoded{kArray};
  Encoder encoder(rt, encoded);
  encoder.length(count);
  for (size_t i = 0; i < count; i++) encoder.value(args[i], 1);

  FnhSink result;
  FnhStatus status =
      self->host_call(self->context, id, encoded.data(), encoded.size(), &result);
  jsi::Value value = result.bytes.empty()
      ? jsi::Value::undefined()
      : Decoder(rt, result.bytes.data(), result.bytes.size()).value();
  if (status == FNH_OK) return value;
  throw jsi::JSError(rt, value.toString(rt).utf8(rt));
}

}  // namespace

extern "C" {

FnhRuntime *fnh_runtime_new(void *context, FnhHostCall host_call,
                            uint32_t max_heap_bytes) {
  try {
    auto gc = ::hermes::vm::GCConfig::Builder().withMaxHeapSize(max_heap_bytes).build();
    auto config = ::hermes::vm::RuntimeConfig::Builder()
                      .withGCConfig(gc)
                      .withMicrotaskQueue(true)
                      .build();
    auto js = facebook::hermes::makeHermesRuntime(config);
    if (!js) return nullptr;
    return new FnhRuntime{std::move(js), context, host_call};
  } catch (...) {
    return nullptr;
  }
}

void fnh_runtime_free(FnhRuntime *runtime) { delete runtime; }

FnhStatus fnh_define(FnhRuntime *self, const uint8_t *name, size_t name_len,
                     uint32_t id, FnhSink *out) {
  return guarded(out, [&] {
    jsi::Runtime &rt = *self->js;
    auto prop = jsi::PropNameID::forUtf8(rt, name, name_len);
    auto function = jsi::Function::createFromHostFunction(
        rt, prop, 0,
        [self, id](jsi::Runtime &rt, const jsi::Value &, const jsi::Value *args,
                   size_t count) { return call_host(self, id, rt, args, count); });
    rt.global().setProperty(rt, prop, function);
  });
}

FnhStatus fnh_evaluate(FnhRuntime *self, const uint8_t *code, size_t len,
                       const uint8_t *url, size_t url_len, FnhSink *out) {
  return guarded(out, [&] {
    auto buffer = std::make_shared<jsi::StringBuffer>(text(code, len));
    self->js->evaluateJavaScript(buffer, text(url, url_len));
  });
}

FnhStatus fnh_call(FnhRuntime *self, const uint8_t *name, size_t name_len,
                   const uint8_t *args, size_t len, FnhSink *out) {
  std::vector<uint8_t> result;
  FnhStatus status = guarded(out, [&] {
    jsi::Runtime &rt = *self->js;
    jsi::Scope scope(rt);
    auto prop = jsi::PropNameID::forUtf8(rt, name, name_len);
    jsi::Value function = rt.global().getProperty(rt, prop);
    if (!function.isObject() || !function.getObject(rt).isFunction(rt)) {
      throw jsi::JSError(rt, "global `" + text(name, name_len) + "` is not a function");
    }
    Decoder decoder(rt, args, len);
    if (decoder.tag() != kArray) throw jsi::JSError(rt, "arguments must be an array");
    std::vector<jsi::Value> values;
    for (uint32_t left = decoder.length(); left > 0; left--) {
      values.push_back(decoder.value(1));
    }
    jsi::Value returned = function.getObject(rt).getFunction(rt).call(
        rt, static_cast<const jsi::Value *>(values.data()), values.size());
    Encoder(rt, result).value(returned, 0);
  });
  if (status == FNH_OK) out->bytes = std::move(result);
  return status;
}

FnhStatus fnh_drain_microtasks(FnhRuntime *self, FnhSink *out) {
  return guarded(out, [&] { self->js->drainMicrotasks(); });
}

FnhSink *fnh_sink_new(void) { return new FnhSink; }
void fnh_sink_free(FnhSink *sink) { delete sink; }

void fnh_sink_write(FnhSink *sink, const uint8_t *data, size_t len) {
  sink->bytes.assign(data, data + len);
}

const uint8_t *fnh_sink_data(const FnhSink *sink, size_t *len) {
  *len = sink->bytes.size();
  return sink->bytes.data();
}

}  // extern "C"
