package dev.ferrousnative.counter

import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Uses the app from outside, the way a person would. */
@RunWith(AndroidJUnit4::class)
class CounterTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)

    private fun waitForText(text: String) =
        assertTrue("never showed: $text", device.wait(Until.hasObject(By.text(text)), 30_000))

    private fun tap(label: String) = device.findObject(By.desc(label)).click()

    @Test
    fun countsAndCallsRust() {
        val context = instrumentation.targetContext
        val intent = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(intent)
        waitForText("0")
        waitForText("0 is not prime, says Rust")

        repeat(3) { tap("Increase") }
        waitForText("3")
        waitForText("3 is prime, says Rust")

        tap("Decrease")
        waitForText("2")

        tap("Find prime")
        waitForText("Prime number 2 is 3")

        // Gradle copies what is in this folder out of the emulator.
        InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")?.let {
            assertTrue(device.takeScreenshot(File(it, "counter.png")))
        }
    }
}
