package dev.ferrousnative

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Reads and writes the format described in crates/core/src/value.rs.
 *
 * Values are `null` (also for `undefined`), [Boolean], [Double], [String],
 * [List] and [Map] with string keys.
 */
internal object Value {
    fun decode(bytes: ByteArray): Any? {
        val buffer = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        val value = read(buffer)
        require(!buffer.hasRemaining()) { "trailing bytes after value" }
        return value
    }

    private fun read(buffer: ByteBuffer): Any? =
        when (val tag = buffer.get().toInt()) {
            0, 1 -> null
            2 -> false
            3 -> true
            4 -> buffer.getDouble()
            5 -> readString(buffer)
            6 -> List(buffer.getInt()) { read(buffer) }
            7 -> buildMap { repeat(buffer.getInt()) { put(readString(buffer), read(buffer)) } }
            else -> throw IllegalArgumentException("unknown tag $tag")
        }

    private fun readString(buffer: ByteBuffer): String {
        val length = buffer.getInt()
        val text = String(buffer.array(), buffer.position(), length, Charsets.UTF_8)
        buffer.position(buffer.position() + length)
        return text
    }

    fun encode(value: Any?): ByteArray =
        ByteArrayOutputStream().also { write(it, value) }.toByteArray()

    private fun write(out: ByteArrayOutputStream, value: Any?) {
        when (value) {
            null -> out.write(1)
            false -> out.write(2)
            true -> out.write(3)
            is Number -> {
                out.write(4)
                val bytes = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN)
                out.write(bytes.putDouble(value.toDouble()).array(), 0, 8)
            }
            is CharSequence -> {
                out.write(5)
                writeString(out, value.toString())
            }
            is List<*> -> {
                out.write(6)
                writeInt(out, value.size)
                value.forEach { write(out, it) }
            }
            is Map<*, *> -> {
                out.write(7)
                writeInt(out, value.size)
                for ((key, item) in value) {
                    writeString(out, key as String)
                    write(out, item)
                }
            }
            else -> throw IllegalArgumentException("${value.javaClass} cannot be sent to JavaScript")
        }
    }

    private fun writeString(out: ByteArrayOutputStream, text: String) {
        val bytes = text.toByteArray()
        writeInt(out, bytes.size)
        out.write(bytes, 0, bytes.size)
    }

    private fun writeInt(out: ByteArrayOutputStream, n: Int) {
        out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(n).array(), 0, 4)
    }
}

/** The props of a widget. Colors are unsigned 32-bit numbers. */
internal class Props(private val values: Map<*, *>) {
    fun has(key: String): Boolean = values[key] != null

    fun flag(key: String): Boolean = values[key] == true

    fun string(key: String): String? = values[key] as? String

    fun float(key: String): Float? = (values[key] as? Double)?.toFloat()

    fun color(key: String): Int? = (values[key] as? Double)?.toLong()?.toInt()

    /** Four numbers, or zeros. */
    fun four(key: String): FloatArray {
        val list = values[key] as? List<*> ?: return FloatArray(4)
        return FloatArray(4) { (list[it] as Double).toFloat() }
    }

    fun list(key: String): List<Props> =
        (values[key] as? List<*>).orEmpty().map { Props(it as Map<*, *>) }

    companion object {
        val EMPTY = Props(emptyMap<String, Any?>())
    }
}
