package dev.ferrousnative

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import java.io.File

/** An error that JavaScript did not catch. */
public class JavaScriptException(message: String, stack: String) :
    RuntimeException(if (stack.isEmpty()) message else "$message\n$stack")

/**
 * A running JavaScript app. Create one per process, usually in your
 * `Application`, and show it with [FerrousSurface].
 *
 * Use it from the main thread only.
 *
 * @param library the name of the Rust library that calls `export_app!`.
 * @param bundle the asset with the app's Hermes bytecode.
 * @param onError called on the main thread for every uncaught JavaScript
 *   error. By default, the app crashes.
 */
public class FerrousApp
private constructor(
    context: Context,
    bundle: String,
    private val onError: (JavaScriptException) -> Unit,
    loadLibraries: () -> Unit,
) {
    public constructor(
        context: Context,
        library: String,
        bundle: String = "main.hbc",
        onError: (JavaScriptException) -> Unit = { throw it },
    ) : this(
        context,
        bundle,
        onError,
        {
            // In this order, so that Java runs each library's setup code.
            listOf("c++_shared", "fbjni", "jsi", "hermesvm", library).forEach(System::loadLibrary)
        },
    )

    /**
     * For unit tests on a computer.
     *
     * @param libraryFile the Rust library, built for that computer with the
     *   `jni` feature. It already contains Hermes.
     */
    public constructor(
        context: Context,
        libraryFile: File,
        bundle: String = "main.hbc",
        onError: (JavaScriptException) -> Unit = { throw it },
    ) : this(context, bundle, onError, { System.load(libraryFile.path) })

    private val metrics = context.applicationContext.resources.displayMetrics
    private val main = Handler(Looper.getMainLooper())
    private val surfaces = HashMap<Int, FerrousSurface>()
    private var nextSurface = 1

    /** Guards [pointer], so that nothing uses the native app after it is gone. */
    private val lock = Any()
    private var pointer = 0L

    init {
        loadLibraries()
        val code = context.assets.open(bundle).use { it.readBytes() }
        val app = NativeBridge.create(Host())
        pointer = app
        NativeBridge.load(app, code, bundle)
        val body = Runnable {
            NativeBridge.run(app)
            synchronized(lock) {
                pointer = 0
                NativeBridge.destroy(app)
            }
        }
        // React and layout both recurse, and need more stack than the default.
        Thread(null, body, "ferrous-js", STACK_SIZE).start()
    }

    /** Stops JavaScript for good, after everything already under way. */
    public fun close() {
        surfaces.values.toList().forEach { it.stop() }
        native { app ->
            NativeBridge.shutdown(app)
            pointer = 0
        }
    }

    private inline fun native(body: (Long) -> Unit) {
        synchronized(lock) { if (pointer != 0L) body(pointer) }
    }

    internal fun startSurface(
        surface: FerrousSurface,
        component: String,
        props: Map<String, Any?>,
        width: Float,
        height: Float,
        scale: Float,
    ): Int {
        val id = nextSurface++
        surfaces[id] = surface
        val encoded = Value.encode(props)
        native { NativeBridge.startSurface(it, id, component, encoded, width, height, scale) }
        return id
    }

    internal fun resizeSurface(id: Int, width: Float, height: Float, scale: Float) =
        native { NativeBridge.resizeSurface(it, id, width, height, scale) }

    internal fun stopSurface(id: Int) {
        surfaces.remove(id)
        native { NativeBridge.stopSurface(it, id) }
    }

    internal fun touch(id: Int, finger: Int, phase: Int, x: Float, y: Float) =
        native { NativeBridge.touch(it, id, finger, phase, x, y) }

    internal fun activate(id: Int, tag: Int) = native { NativeBridge.activate(it, id, tag) }

    /** Called by Rust on the JavaScript thread. */
    private inner class Host : NativeHost {
        override fun onMount(surface: Int, batch: ByteArray) {
            val ops = Value.decode(batch) as List<*>
            main.post { surfaces[surface]?.mount(ops) }
        }

        override fun measureText(content: ByteArray, maxWidth: Float): Long {
            val text = TextLayout(Props(Value.decode(content) as Map<*, *>), metrics)
            val pixels = if (maxWidth < 0) null else (maxWidth * metrics.density + 0.01f).toInt()
            val layout = text.layout(pixels)
            val width = (layout.width / metrics.density).toRawBits().toLong()
            val height = (layout.height / metrics.density).toRawBits().toLong()
            return (width shl 32) or (height and 0xffffffffL)
        }

        override fun log(level: Int, message: String) {
            val priority =
                when (level) {
                    0 -> Log.DEBUG
                    2 -> Log.WARN
                    3 -> Log.ERROR
                    else -> Log.INFO
                }
            Log.println(priority, "JavaScript", message)
        }

        override fun onError(message: String, stack: String) {
            main.post { onError(JavaScriptException(message, stack)) }
        }
    }

    private companion object {
        const val STACK_SIZE = 8L shl 20
    }
}
