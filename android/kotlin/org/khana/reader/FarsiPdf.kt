package org.khana.reader

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.text.Layout
import android.text.StaticLayout
import android.text.TextDirectionHeuristics
import android.text.TextPaint
import java.io.IOException
import java.io.OutputStream

/**
 * The translated PDF on Android, as src/ffi/typeset.rs lays it out on the Mac with CoreText: A4
 * pages, the app's font (Vazirmatn), each block right to left with Android's own Farsi shaping
 * (letters joined) and line breaking; paragraphs justified, 1.4 line height, the page number in
 * Persian digits at the foot. Each block is its own layout, cut across pages line by line.
 *
 * The input is the Rust core's records (src/ffi/typeset.rs): a kind byte ('T' the title, 'S' the
 * line under it, 'H' a page's heading, 'P' a paragraph) and UTF-8 text, separated by 0x1E. Only
 * the app's own text comes here (a book's translation), never a document.
 */
internal object FarsiPdf {
    private const val W = 595
    private const val H = 842
    private const val LEFT = 56f
    private const val WIDTH = 483f
    private const val TOP = 842f - 786
    private const val BOTTOM = 842f - 70
    private const val INK = Color.BLACK
    private val GREY = Color.rgb(115, 115, 115)

    private fun loadFont(ctx: Context): Typeface = try {
        Typeface.createFromAsset(ctx.assets, "fonts/Vazirmatn.ttf")
    } catch (_: RuntimeException) {
        Typeface.DEFAULT
    }

    @Throws(IOException::class)
    fun write(ctx: Context, recs: ByteArray, out: OutputStream) {
        val font = loadFont(ctx)
        val title = paint(font, 18f, INK, 700)
        val small = paint(font, 9f, GREY, 400)
        val text = paint(font, 12f, INK, 400)
        val pdf = PdfDocument()
        try {
            val p = Pages(pdf, small)
            var i = 0
            while (i < recs.size && p.number < 20000) {
                if (Server.isLocked()) throw IOException("locked")
                var j = i
                while (j < recs.size && recs[j] != 0x1E.toByte()) j++
                if (j > i + 1) {
                    val kind = recs[i].toInt().toChar()
                    val body = String(recs, i + 1, j - i - 1, Charsets.UTF_8)
                    val paint = when (kind) { 'T' -> title; 'P' -> text; else -> small }
                    val before = if (kind == 'H') 14f else 0f
                    val after = when (kind) { 'S' -> 18f; 'P' -> 8f; else -> 4f }
                    val l = StaticLayout.Builder.obtain(body, 0, body.length, paint, WIDTH.toInt())
                        .setAlignment(if (kind == 'T' || kind == 'S') Layout.Alignment.ALIGN_CENTER else Layout.Alignment.ALIGN_NORMAL)
                        .setTextDirection(TextDirectionHeuristics.RTL)
                        .setLineSpacing(0f, 1.4f)
                        .setIncludePad(true)
                        .setBreakStrategy(Layout.BREAK_STRATEGY_HIGH_QUALITY)
                        .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE)
                        .setJustificationMode(if (kind == 'P') Layout.JUSTIFICATION_MODE_INTER_WORD else Layout.JUSTIFICATION_MODE_NONE)
                        .build()
                    // Avoid orphan page headings at the very bottom of a PDF page.
                    if (kind == 'H' && p.page != null && BOTTOM - (p.y + before) < 84f) {
                        p.startFreshPage()
                    } else if (p.page != null && p.y > TOP) {
                        p.y += before
                    }
                    p.draw(l)
                    p.y += after
                }
                i = j + 1
            }
            if (Server.isLocked()) throw IOException("locked")
            p.finishPage()
            pdf.writeTo(out)
        } finally {
            pdf.close()
        }
    }

    private fun paint(font: Typeface, size: Float, ink: Int, weight: Int): TextPaint = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply {
        typeface = font
        textSize = size
        color = ink
        setFontVariationSettings("'wght' $weight")
    }

    /** The pages being filled: the open page and how far down it is. */
    private class Pages(val pdf: PdfDocument, val numbers: TextPaint) {
        var page: PdfDocument.Page? = null
        var number = 0
        var y = 0f

        fun startFreshPage() = newPage()

        private fun newPage() {
            finishPage()
            number++
            page = pdf.startPage(PdfDocument.PageInfo.Builder(W, H, number).create())
            y = TOP
        }

        /** Draws the layout from y on, line by line, onto as many pages as it needs. */
        fun draw(l: StaticLayout) {
            var line = 0
            val n = l.lineCount
            while (line < n && number < 20000) {
                if (page == null || BOTTOM - y < 20) newPage()
                // the lines that fit on this page from `line` on
                var last = line
                val top = l.getLineTop(line).toFloat()
                while (last < n && y + (l.getLineBottom(last) - top) <= BOTTOM) last++
                if (last == line) {
                    // (not even one line fits: the next page; a line taller than a page is cut)
                    if (y == TOP) last = line + 1
                    else {
                        newPage()
                        continue
                    }
                }
                val height = l.getLineBottom(last - 1) - top
                val c = page!!.canvas
                c.save()
                c.clipRect(LEFT, y - 4f, LEFT + WIDTH, y + height + 6f)
                c.translate(LEFT, y - top)
                l.draw(c)
                c.restore()
                y += height
                line = last
                if (line < n) y = BOTTOM // (the rest on the next page)
            }
        }

        fun finishPage() {
            val done = page ?: return
            val num = Widget.digits(number)
            done.canvas.drawText(num, (W - numbers.measureText(num)) / 2, (H - 40).toFloat(), numbers)
            pdf.finishPage(done)
            page = null
        }
    }
}
