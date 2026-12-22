package dev.ferrousnative

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.Build
import android.text.StaticLayout
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo

/** Where Rust put a widget, in pixels relative to its parent. */
internal class Frame : ViewGroup.LayoutParams(0, 0) {
    var x = 0
    var y = 0
}

/** A [ViewGroup] whose children are exactly where their [Frame] says. */
internal abstract class FrameLayout(context: Context) : ViewGroup(context) {
    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            val frame = child.layoutParams
            child.measure(exactly(frame.width), exactly(frame.height))
        }
        setMeasuredDimension(MeasureSpec.getSize(widthSpec), MeasureSpec.getSize(heightSpec))
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            val frame = child.layoutParams as Frame
            child.layout(frame.x, frame.y, frame.x + frame.width, frame.y + frame.height)
        }
    }

    override fun checkLayoutParams(params: LayoutParams) = params is Frame

    private fun exactly(size: Int) = MeasureSpec.makeMeasureSpec(size, MeasureSpec.EXACTLY)
}

/** Paints the background and border that every widget can have. */
internal class Box(private val density: Float) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private var background: Int? = null
    private var borderColor = 0
    private var borderWidth = FloatArray(4)
    private var radius = FloatArray(4)
    private val outer = Path()
    private val inner = Path()

    fun update(props: Props) {
        background = props.color("backgroundColor")
        borderColor = props.color("borderColor") ?: 0
        borderWidth = props.four("borderWidth").pixels()
        radius = props.four("borderRadius").pixels()
    }

    fun draw(canvas: Canvas, width: Int, height: Int) {
        shape(width, height)
        background?.let {
            paint.color = it
            canvas.drawPath(outer, paint)
        }
        if (borderWidth.any { it > 0 }) {
            paint.color = borderColor
            val ring = Path(outer).apply { op(inner, Path.Op.DIFFERENCE) }
            canvas.drawPath(ring, paint)
        }
    }

    /** Keeps later drawing inside the border. */
    fun clip(canvas: Canvas, width: Int, height: Int) {
        shape(width, height)
        canvas.clipPath(inner)
    }

    private fun shape(width: Int, height: Int) {
        val (top, right, bottom, left) = borderWidth.asList()
        // As in CSS, corners that would overlap shrink together.
        val (tl, tr, br, bl) = radius.asList()
        val sides = listOf(tl + tr to width, tr + br to height, br + bl to width, bl + tl to height)
        val shrink = sides.minOf { (sum, size) -> if (sum > size) size / sum else 1f }
        outer.rewind()
        outer.addRoundRect(
            RectF(0f, 0f, width.toFloat(), height.toFloat()),
            FloatArray(8) { radius[it / 2] * shrink },
            Path.Direction.CW,
        )
        // How much border eats into each corner: horizontal, then vertical.
        val eaten = floatArrayOf(left, top, right, top, right, bottom, left, bottom)
        inner.rewind()
        inner.addRoundRect(
            RectF(left, top, maxOf(left, width - right), maxOf(top, height - bottom)),
            FloatArray(8) { maxOf(0f, radius[it / 2] * shrink - eaten[it]) },
            Path.Direction.CW,
        )
    }

    private fun FloatArray.pixels() = FloatArray(size) { this[it] * density }
}

/** A `View`. */
internal class BoxView(context: Context) : FrameLayout(context), Widget {
    private val box = Box(resources.displayMetrics.density)
    private var clip = false

    init {
        setWillNotDraw(false)
        clipChildren = false
    }

    override fun update(props: Props) {
        box.update(props)
        clip = props.flag("clip")
        applyCommon(props)
        invalidate()
    }

    override fun onDraw(canvas: Canvas) = box.draw(canvas, width, height)

    override fun dispatchDraw(canvas: Canvas) {
        if (!clip) return super.dispatchDraw(canvas)
        val saved = canvas.save()
        box.clip(canvas, width, height)
        super.dispatchDraw(canvas)
        canvas.restoreToCount(saved)
    }
}

/** A `Text`. */
internal class TextView(context: Context) : View(context), Widget {
    private val box = Box(resources.displayMetrics.density)
    private var content = TextLayout(Props.EMPTY, resources.displayMetrics)
    private var layout: StaticLayout? = null
    private var insets = IntArray(4)

    val text: CharSequence
        get() = content.text

    override fun update(props: Props) {
        box.update(props)
        content = TextLayout(props, resources.displayMetrics)
        layout = null
        applyCommon(props)
        invalidate()
    }

    /** Top, right, bottom, left, in pixels. */
    fun setInsets(insets: IntArray) {
        if (this.insets.contentEquals(insets)) return
        this.insets = insets
        layout = null
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        box.draw(canvas, width, height)
        val (top, right, _, left) = insets.asList()
        val available = maxOf(0, width - left - right)
        val layout = layout?.takeIf { it.width == available }
            ?: content.build(available).also { layout = it }
        canvas.translate(left.toFloat(), top.toFloat())
        layout.draw(canvas)
    }

    override fun hasOverlappingRendering() = false
}

/** Something Rust can create and update. */
internal interface Widget {
    /** Applies the complete props. Anything absent returns to its default. */
    fun update(props: Props)
}

/** Applies what all widgets have in common. */
private fun View.applyCommon(props: Props) {
    alpha = props.float("opacity") ?: 1f
    visibility = if (props.flag("hidden")) View.INVISIBLE else View.VISIBLE

    val label = props.string("accessibilityLabel")
    val pressable = props.flag("pressable")
    contentDescription = label
    isEnabled = !props.flag("disabled")
    // Rust handles touches. This is for keyboards and screen readers, which
    // FerrousSurface answers with a click listener.
    isClickable = pressable
    isFocusable = pressable
    importantForAccessibility =
        if (props.flag("accessible") || pressable || label != null) {
            View.IMPORTANT_FOR_ACCESSIBILITY_YES
        } else {
            View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        }
    accessibilityDelegate = Semantics(props)
}

/** Describes a widget to screen readers and UI tests. */
private class Semantics(private val props: Props) : View.AccessibilityDelegate() {
    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(host, info)
        val role = props.string("accessibilityRole")
        info.className =
            when {
                role == "button" -> "android.widget.Button"
                role == "image" -> "android.widget.ImageView"
                host is TextView -> "android.widget.TextView"
                else -> "android.view.ViewGroup"
            }
        if (Build.VERSION.SDK_INT >= 28 && role == "header") info.isHeading = true
        if (Build.VERSION.SDK_INT >= 26) info.hintText = props.string("accessibilityHint")
        if (host is TextView) info.text = host.text
        info.viewIdResourceName = props.string("testID")
    }
}
