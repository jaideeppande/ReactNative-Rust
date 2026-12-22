package dev.ferrousnative

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import kotlin.math.roundToInt

/**
 * A view that shows a component of a [FerrousApp]. Put it anywhere in your
 * layout. It starts once it has a size.
 *
 * @param component the name passed to `AppRegistry.registerComponent`.
 * @param props passed to the component. May contain strings, numbers, booleans,
 *   lists, maps with string keys, and null.
 */
@SuppressLint("ViewConstructor")
public class FerrousSurface(
    context: Context,
    private val app: FerrousApp,
    private val component: String,
    private val props: Map<String, Any?> = emptyMap(),
) : ViewGroup(context) {
    private val content = Root(context)
    private val density = resources.displayMetrics.density
    private val widgets = HashMap<Int, View>()
    private var id = 0

    init {
        clipChildren = false
        addView(content)
    }

    /** Unmounts the component. The view stays empty from then on. */
    public fun stop() {
        if (id > 0) app.stopSurface(id)
        id = -1
        content.removeAllViews()
        widgets.clear()
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val width = getDefaultSize(suggestedMinimumWidth, widthSpec)
        val height = getDefaultSize(suggestedMinimumHeight, heightSpec)
        content.measure(
            MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY),
        )
        setMeasuredDimension(width, height)
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        content.layout(0, 0, r - l, b - t)
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        if (width == 0 || height == 0) return
        val (w, h) = Pair(width / density, height / density)
        when {
            id == 0 -> id = app.startSurface(this, component, props, w, h, density)
            id > 0 -> app.resizeSurface(id, w, h, density)
        }
    }

    // All touches go to Rust, which finds out what they hit.
    override fun onInterceptTouchEvent(event: MotionEvent): Boolean = true

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN ->
                send(event, event.actionIndex, 0)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP ->
                send(event, event.actionIndex, 2)
            MotionEvent.ACTION_MOVE -> for (i in 0 until event.pointerCount) send(event, i, 1)
            MotionEvent.ACTION_CANCEL -> for (i in 0 until event.pointerCount) send(event, i, 3)
        }
        return true
    }

    private fun send(event: MotionEvent, index: Int, phase: Int) {
        if (id <= 0) return
        val (x, y) = Pair(event.getX(index) / density, event.getY(index) / density)
        app.touch(id, event.getPointerId(index), phase, x, y)
    }

    /** Carries out a batch of `MountOp`s, in order. */
    internal fun mount(batch: List<*>) {
        if (id <= 0) return
        for (op in batch) {
            op as List<*>
            fun int(i: Int) = (op[i] as Double).toInt()
            when (val code = int(0)) {
                0 -> widgets[int(1)] = create(int(1), op[2] as String)
                1 -> (widget(int(1)) as Widget).update(Props(op[2] as Map<*, *>))
                2 -> container(int(1)).addView(widget(int(3)), int(2))
                3 -> container(int(1)).removeView(widget(int(2)))
                4 -> widgets.remove(int(1))
                5 -> setFrame(widget(int(1)), op)
                else -> error("unknown mount operation $code")
            }
        }
    }

    private fun widget(tag: Int): View = widgets[tag] ?: error("no widget has tag $tag")

    private fun container(tag: Int): ViewGroup =
        if (tag == 0) content else widget(tag) as ViewGroup

    private fun create(tag: Int, kind: String): View {
        val view =
            when (kind) {
                "view" -> BoxView(context)
                "text" -> TextView(context)
                else -> error("unknown kind of widget: $kind")
            }
        view.layoutParams = Frame()
        view.setOnClickListener { if (id > 0) app.activate(id, tag) }
        return view
    }

    private fun setFrame(view: View, op: List<*>) {
        // Rust already aligned these to pixels, so this only removes noise.
        fun pixels(i: Int) = ((op[i] as Double) * density).roundToInt()
        val frame = view.layoutParams as Frame
        frame.x = pixels(2)
        frame.y = pixels(3)
        frame.width = pixels(4)
        frame.height = pixels(5)
        if (view is TextView) view.setInsets(IntArray(4) { pixels(6 + it) })
        view.requestLayout()
    }

    private class Root(context: Context) : FrameLayout(context) {
        init {
            clipChildren = false
        }
    }
}
