package dev.ferrousnative

/**
 * The Rust side of the bridge: crates/runtime/src/ffi/java.rs.
 *
 * `app` is a pointer from [create]. It must not be used after [destroy], and
 * [destroy] must not overlap with any other call. [FerrousApp] ensures that.
 */
internal object NativeBridge {
    @JvmStatic external fun create(host: NativeHost): Long

    /** Runs the app on the current thread until [shutdown]. */
    @JvmStatic external fun run(app: Long)

    @JvmStatic external fun shutdown(app: Long)

    @JvmStatic external fun destroy(app: Long)

    @JvmStatic external fun load(app: Long, code: ByteArray, url: String)

    @JvmStatic
    external fun startSurface(
        app: Long,
        surface: Int,
        name: String,
        props: ByteArray,
        width: Float,
        height: Float,
        scale: Float,
    )

    @JvmStatic
    external fun resizeSurface(app: Long, surface: Int, width: Float, height: Float, scale: Float)

    @JvmStatic external fun stopSurface(app: Long, surface: Int)

    /** [phase] is 0 begin, 1 move, 2 end, 3 cancel. */
    @JvmStatic
    external fun touch(app: Long, surface: Int, id: Int, phase: Int, x: Float, y: Float)

    @JvmStatic external fun activate(app: Long, surface: Int, tag: Int)
}

/** What Rust calls. Always on the JavaScript thread. */
internal interface NativeHost {
    /** Shows an encoded batch of mount operations. */
    fun onMount(surface: Int, batch: ByteArray)

    /**
     * Measures encoded text. A negative [maxWidth] means unlimited. Returns the
     * bits of the width and of the height, as floats, in one long.
     */
    fun measureText(content: ByteArray, maxWidth: Float): Long

    /** [level] is 0 debug, 1 info, 2 warning, 3 error. */
    fun log(level: Int, message: String)

    fun onError(message: String, stack: String)
}
