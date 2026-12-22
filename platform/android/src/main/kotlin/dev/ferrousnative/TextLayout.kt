package dev.ferrousnative

import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.os.Build
import android.text.Layout
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.text.style.LineHeightSpan
import android.text.style.MetricAffectingSpan
import android.util.DisplayMetrics
import android.util.TypedValue
import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Turns the text content of a widget into something that can be measured and
 * drawn. Both use this, so they cannot disagree. Safe on any thread.
 */
internal class TextLayout(props: Props, private val metrics: DisplayMetrics) {
    private val alignment =
        when (props.string("align")) {
            "center" -> Layout.Alignment.ALIGN_CENTER
            "right" -> Layout.Alignment.ALIGN_OPPOSITE
            else -> Layout.Alignment.ALIGN_NORMAL
        }
    private val justify = props.string("align") == "justify"
    private val maxLines = props.float("numberOfLines")?.toInt() ?: Int.MAX_VALUE
    private val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { density = metrics.density }

    val text: CharSequence = SpannableStringBuilder().apply {
        for (span in props.list("spans")) {
            val start = length
            append(span.string("text").orEmpty())
            fun set(what: Any) = setSpan(what, start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            set(FontSpan(span, ::scaled))
            span.float("lineHeight")?.let { set(FixedLineHeight(scaled(it).roundToInt())) }
        }
    }

    /** Applies the user's font size setting. */
    private fun scaled(size: Float): Float =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, size, metrics)

    /** Lays the text out in at most [maxWidth] pixels, or on one line per paragraph. */
    fun layout(maxWidth: Int?): StaticLayout {
        val natural = ceil(Layout.getDesiredWidth(text, paint)).toInt()
        val width = if (maxWidth == null) natural else minOf(natural, maxWidth)
        return build(width.coerceAtLeast(0))
    }

    /** Lays the text out to fill exactly [width] pixels. */
    fun build(width: Int): StaticLayout {
        val builder =
            StaticLayout.Builder.obtain(text, 0, text.length, paint, width)
                .setAlignment(alignment)
                .setMaxLines(maxLines)
        if (maxLines != Int.MAX_VALUE) builder.setEllipsize(TextUtils.TruncateAt.END)
        if (justify && Build.VERSION.SDK_INT >= 26) {
            builder.setJustificationMode(Layout.JUSTIFICATION_MODE_INTER_WORD)
        }
        return builder.build()
    }
}

/** Every attribute of one run of text. */
private class FontSpan(props: Props, scaled: (Float) -> Float) : MetricAffectingSpan() {
    private val color = props.color("color") ?: Color.BLACK
    private val size = scaled(props.float("fontSize") ?: 14f)
    private val letterSpacing = scaled(props.float("letterSpacing") ?: 0f)
    private val underline = props.flag("underline")
    private val strike = props.flag("strike")
    private val typeface = typeface(props)

    override fun updateMeasureState(paint: TextPaint) {
        paint.typeface = typeface
        paint.textSize = size
        // Android wants this relative to the font size.
        paint.letterSpacing = if (size > 0) letterSpacing / size else 0f
    }

    override fun updateDrawState(paint: TextPaint) {
        updateMeasureState(paint)
        paint.color = color
        paint.isUnderlineText = underline
        paint.isStrikeThruText = strike
    }

    private fun typeface(props: Props): Typeface {
        val weight = props.float("fontWeight")?.toInt() ?: 400
        val italic = props.flag("italic")
        val family = Typeface.create(props.string("fontFamily"), Typeface.NORMAL)
        if (Build.VERSION.SDK_INT >= 28) return Typeface.create(family, weight, italic)
        // Older versions only know normal and bold.
        val bold = if (weight >= 600) Typeface.BOLD else 0
        return Typeface.create(family, bold or if (italic) Typeface.ITALIC else 0)
    }
}

/** Makes every line exactly this high, with the text centered in it. */
private class FixedLineHeight(private val height: Int) : LineHeightSpan {
    override fun chooseHeight(
        text: CharSequence,
        start: Int,
        end: Int,
        startOfLine: Int,
        lineTop: Int,
        metrics: Paint.FontMetricsInt,
    ) {
        val extra = height - (metrics.descent - metrics.ascent)
        metrics.ascent -= extra - extra / 2
        metrics.descent += extra / 2
        metrics.top = metrics.ascent
        metrics.bottom = metrics.descent
    }
}
