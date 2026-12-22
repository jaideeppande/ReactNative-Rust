package dev.ferrousnative.counter

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Looper
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import dev.ferrousnative.FerrousApp
import dev.ferrousnative.FerrousSurface
import dev.ferrousnative.JavaScriptException
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * Runs the real app (JavaScript, Hermes, Rust, Kotlin, Android's own text and
 * drawing code) without a device. Only the operating system is simulated.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = android.app.Application::class, qualifiers = "w400dp-h800dp-xhdpi")
class CounterOnThisComputerTest {
    private val errors = mutableListOf<JavaScriptException>()
    private lateinit var app: FerrousApp
    private lateinit var activity: Activity
    private lateinit var surface: FerrousSurface

    @Before
    fun start() {
        activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        app =
            FerrousApp(
                activity,
                libraryFile = File(System.getProperty("counter.library")!!),
                onError = errors::add,
            )
        surface = FerrousSurface(activity, app, "Counter")
        activity.setContentView(surface)
        waitFor("the first render") { find { it.viewIdResourceName == "count" } != null }
    }

    @After
    fun stop() {
        app.close()
        assertEquals(emptyList<JavaScriptException>(), errors)
    }

    private fun waitFor(what: String, condition: () -> Boolean) {
        val end = System.nanoTime() + 10_000_000_000
        while (true) {
            shadowOf(Looper.getMainLooper()).idle()
            if (condition()) return
            assertTrue("timed out waiting for $what; errors: $errors", System.nanoTime() < end)
            Thread.sleep(5)
        }
    }

    private fun views(root: View = surface): Sequence<View> = sequence {
        yield(root)
        if (root is ViewGroup) for (i in 0 until root.childCount) yieldAll(views(root.getChildAt(i)))
    }

    private fun find(matches: (AccessibilityNodeInfo) -> Boolean): View? =
        views().find { matches(it.createAccessibilityNodeInfo()) }

    private fun button(label: String): View = find { it.contentDescription == label }!!

    private fun text(id: String): String =
        find { it.viewIdResourceName == id }!!.createAccessibilityNodeInfo().text.toString()

    private fun touch(action: Int, view: View) {
        val at = IntArray(2).also(view::getLocationInWindow)
        val now = SystemClock.uptimeMillis()
        val (x, y) = Pair(at[0] + view.width / 2f, at[1] + view.height / 2f)
        val event = MotionEvent.obtain(now, now, action, x, y, 0)
        activity.window.decorView.dispatchTouchEvent(event)
        event.recycle()
    }

    private fun tap(label: String) {
        val view = button(label)
        touch(MotionEvent.ACTION_DOWN, view)
        touch(MotionEvent.ACTION_UP, view)
    }

    private fun screenshot(name: String): Bitmap {
        val bitmap = Bitmap.createBitmap(surface.width, surface.height, Bitmap.Config.ARGB_8888)
        surface.draw(Canvas(bitmap))
        val folder = File(System.getProperty("counter.screenshots")!!).apply { mkdirs() }
        File(folder, "$name.png").outputStream().use {
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
        return bitmap
    }

    @Test
    fun countsAndCallsRust() {
        assertEquals("0", text("count"))
        repeat(3) { tap("Increase") }
        waitFor("3") { text("count") == "3" }
        assertEquals("3 is prime, says Rust", text("caption"))
        tap("Decrease")
        waitFor("2") { text("count") == "2" }
        tap("Find prime")
        waitFor("the answer") { text("answer") == "Prime number 2 is 3" }
        screenshot("counter")
    }

    @Test
    fun looksRight() {
        val bitmap = screenshot("start")
        assertEquals(0xfff4f1ee.toInt(), bitmap.getPixel(2, 2))
        val button = button("Increase")
        val at = IntArray(2).also(button::getLocationInWindow)
        // Inside the button but clear of its text, and outside its round corner.
        assertEquals(0xffb7410e.toInt(), bitmap.getPixel(at[0] + 30, at[1] + button.height / 2))
        assertEquals(0xfff4f1ee.toInt(), bitmap.getPixel(at[0], at[1]))

        touch(MotionEvent.ACTION_DOWN, button)
        val middle = { screenshot("pressed").getPixel(at[0] + 30, at[1] + button.height / 2) }
        waitFor("the pressed color") { middle() == 0xff8a3b12.toInt() }
        touch(MotionEvent.ACTION_CANCEL, button)
        waitFor("the normal color") { middle() == 0xffb7410e.toInt() }
        assertEquals("0", text("count"))
    }

    @Test
    fun worksWithScreenReaders() {
        val button = button("Increase")
        val info = button.createAccessibilityNodeInfo()
        assertEquals("android.widget.Button", info.className)
        assertTrue(info.isClickable)
        assertTrue(button.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, null))
        waitFor("1") { text("count") == "1" }
    }

    @Test
    fun followsTheSizeOfItsView() {
        val before = button("Increase").width
        surface.layoutParams = FrameLayout.LayoutParams(400, 800)
        waitFor("a narrower button") { button("Increase").width < before }
        assertEquals(400, surface.width)
        assertEquals("0", text("count"))
    }

    @Test
    fun stoppingRemovesEverything() {
        surface.stop()
        waitFor("an empty surface") { views().count() == 2 }
    }
}
