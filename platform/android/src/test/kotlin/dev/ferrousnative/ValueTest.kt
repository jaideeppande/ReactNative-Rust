package dev.ferrousnative

import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class ValueTest {
    @Test
    fun roundTrips() {
        val value =
            mapOf(
                "text" to "héllo 👋",
                "list" to listOf(null, true, false, 1.5, -0.0, emptyList<Any>()),
                "empty" to emptyMap<String, Any>(),
            )
        assertEquals(value, Value.decode(Value.encode(value)))
    }

    /** Rust, Kotlin and Swift all read the same examples. */
    @Test
    fun matchesTheSharedVectors() {
        val expected =
            listOf(
                null, // `undefined`, which Kotlin does not have.
                null,
                false,
                true,
                -1.5,
                "h\u00e9\ud83e\udd80",
                listOf(1.0, "a", null),
                mapOf("a" to true, "b" to listOf(mapOf("c" to 2.0))),
            )
        val vectors =
            File("../../testdata/value-vectors.txt")
                .readLines()
                .filter { it.isNotEmpty() && !it.startsWith("#") }
                .map { line -> line.substringBefore(' ').chunked(2).map { it.toInt(16).toByte() } }
                .map { it.toByteArray() }
        assertEquals(expected, vectors.map(Value::decode))
        for (vector in vectors.drop(1)) {
            assertArrayEquals(vector, Value.encode(Value.decode(vector)))
        }
    }

    @Test
    fun rejectsDamagedData() {
        for (bytes in listOf(byteArrayOf(), byteArrayOf(9), byteArrayOf(4, 0), byteArrayOf(1, 1))) {
            assertThrows(Exception::class.java) { Value.decode(bytes) }
        }
    }
}
