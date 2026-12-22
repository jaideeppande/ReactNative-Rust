package dev.ferrousnative.counter

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.widget.FrameLayout
import dev.ferrousnative.FerrousApp
import dev.ferrousnative.FerrousSurface

class CounterApplication : Application() {
    val app by lazy { FerrousApp(this, library = "counter") }
}

class MainActivity : Activity() {
    private lateinit var surface: FerrousSurface

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        surface = FerrousSurface(this, (application as CounterApplication).app, "Counter")
        // Keeps the app clear of the status and navigation bars.
        val frame = FrameLayout(this).apply { fitsSystemWindows = true }
        frame.addView(surface)
        setContentView(frame)
    }

    override fun onDestroy() {
        surface.stop()
        super.onDestroy()
    }
}
