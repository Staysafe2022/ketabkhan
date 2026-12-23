package org.khana.reader

import java.util.regex.Pattern
import kotlin.math.min

/** Sentence and natural-clause boundaries shared by native foreground and screen-off reading. Offsets are UTF-16.
 *  (Character's own tests are used on purpose, not Kotlin's isWhitespace and trim: those also take a non-breaking space.) */
internal object SpeechPieces {
    class Piece(source: String, @JvmField val start: Int, @JvmField val end: Int) {
        @JvmField val text: String = source.substring(start, end).trim { it <= ' ' }
    }

    private val INITIAL = Pattern.compile("(?:^|\\s)(?:(?:Mr|Mrs|Ms|Dr|Prof|Sr|Jr|St|vs|e\\.g|i\\.e)\\.|(?:[A-Z]\\.)+)$", Pattern.CASE_INSENSITIVE)
    private const val CLAUSE_BREAKS = "،,؛;:—–"

    fun split(text: String): List<Piece> {
        val out = ArrayList<Piece>()
        var first = 0
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c !in ".!?؟…") { i++; continue }
            if (c == '.') {
                val before = if (i > 0) text[i - 1] else ' '
                val after = if (i + 1 < text.length) text[i + 1] else ' '
                if ((Character.isDigit(before) && Character.isDigit(after)) || (asciiLetter(before) && asciiLetter(after))
                    || INITIAL.matcher(text.substring(first, i + 1)).find()) { i++; continue }
            }
            var end = i + 1
            while (end < text.length && text[end] in ".!?؟…\"'’”»)]") end++
            while (end < text.length && Character.isWhitespace(text[end])) end++
            add(out, text, first, end)
            first = end
            i = end
        }
        if (first < text.length) add(out, text, first, text.length)
        return out
    }

    /** Splits long sentences (>140 chars, or >72 chars during fast startup) at natural Persian clause punctuation
     *  so synthesis stays fast and pipelines evenly without cutting mid-phrase (which causes skipped words). */
    fun clauses(text: String, p: Piece, isFirst: Boolean, fastStart: Boolean): List<Piece> {
        if (isFirst) {
            val h = head(text, p)
            if (h.size > 1) return listOf(h[0]) + clauses(text, h[1], false, fastStart)
        }
        // Keep Android TTS requests balanced so natural clauses stay intact without cutting mid-phrase,
        // while staying short enough (~16-20 words) that FlowLM never drifts at clause tails.
        val maxLen = if (fastStart) 68 else 94
        val minSpan = if (fastStart) 28 else 40
        val aheadMax = if (fastStart) 92 else 128
        if (p.end - p.start <= maxLen) return listOf(p)
        val out = ArrayList<Piece>()
        var cur = p.start
        while (p.end - cur > maxLen) {
            val limit = min(p.end - 18, cur + maxLen)
            val minCut = min(limit, cur + minSpan)
            var cut = -1
            // Keep this known troublesome sentence ending together as a short request. Splitting
            // immediately before «به کجا ختم شد» avoids leaving «ختم شد» at a long clause tail.
            val questionTail = text.indexOf("به کجا ختم شد", cur + minSpan)
            if (questionTail >= 0 && questionTail < p.end && questionTail <= cur + aheadMax) cut = questionTail
            // Prefer the last natural clause punctuation within [minCut, limit]
            if (cut < 0) for (i in limit downTo minCut) if (text[i] in CLAUSE_BREAKS) { cut = i + 1; break }
            // If no punctuation before maxLen, look ahead slightly before forcing a word cut
            if (cut < 0) for (i in limit + 1..min(p.end - 14, cur + aheadMax)) if (text[i] in CLAUSE_BREAKS) { cut = i + 1; break }
            if (cut < 0) {
                cut = limit
                while (cut > minCut && !Character.isWhitespace(text[cut])) cut--
                if (cut <= minCut) cut = limit
            }
            while (cut < p.end && Character.isWhitespace(text[cut])) cut++
            if (cut <= cur || cut >= p.end) break
            if (hasAlnum(text, cur, cut)) out.add(Piece(text, cur, cut))
            cur = cut
        }
        if (cur < p.end && hasAlnum(text, cur, p.end)) out.add(Piece(text, cur, p.end))
        if (out.isEmpty()) out.add(p)
        return out
    }

    /** The first piece of a reading, cut early when long so spoken audio starts in ~1-2s after pressing play. */
    private fun head(text: String, p: Piece): List<Piece> {
        if (p.end - p.start > 42) {
            for (i in p.start + 12..min(p.end - 14, p.start + 58)) {
                if (text[i] !in CLAUSE_BREAKS) continue
                var cut = i + 1
                while (cut < p.end && Character.isWhitespace(text[cut])) cut++
                if (hasAlnum(text, p.start, cut) && hasAlnum(text, cut, p.end)) return listOf(Piece(text, p.start, cut), Piece(text, cut, p.end))
            }
            if (p.end - p.start > 68) {
                var cut = min(p.end - 18, p.start + 46)
                while (cut > p.start + 20 && !Character.isWhitespace(text[cut])) cut--
                while (cut < p.end && Character.isWhitespace(text[cut])) cut++
                if (cut > p.start + 20 && cut < p.end && hasAlnum(text, p.start, cut) && hasAlnum(text, cut, p.end))
                    return listOf(Piece(text, p.start, cut), Piece(text, cut, p.end))
            }
        }
        return listOf(p)
    }

    private fun hasAlnum(s: String, a: Int, b: Int): Boolean = s.substring(a, b).codePoints().anyMatch(Character::isLetterOrDigit)

    private fun asciiLetter(c: Char): Boolean = c in 'a'..'z' || c in 'A'..'Z'

    private fun add(out: MutableList<Piece>, text: String, first: Int, end: Int) {
        var start = first
        while (end - start > 600) {
            var cut = start + 600
            while (cut > start && !Character.isWhitespace(text[cut])) cut--
            if (cut == start) { cut = start + 600; if (Character.isHighSurrogate(text[cut - 1])) cut-- }
            if (hasAlnum(text, start, cut)) out.add(Piece(text, start, cut))
            start = cut
            while (start < end && Character.isWhitespace(text[start])) start++
        }
        if (hasAlnum(text, start, end)) out.add(Piece(text, start, end))
    }
}
