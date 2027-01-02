package org.khana.reader

import java.util.regex.Pattern
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** Sentence and natural-clause boundaries shared by native foreground and screen-off reading. Offsets are UTF-16.
 *  (Character's own tests are used on purpose, not Kotlin's isWhitespace and trim: those also take a non-breaking space.) */
internal object SpeechPieces {
    class Piece(source: String, @JvmField val start: Int, @JvmField val end: Int) {
        @JvmField val text: String = source.substring(start, end).trim { it <= ' ' }
    }

    private val INITIAL = Pattern.compile("(?:^|\\s)(?:(?:Mr|Mrs|Ms|Dr|Prof|Sr|Jr|St|vs|e\\.g|i\\.e)\\.|(?:[A-Z]\\.)+)$", Pattern.CASE_INSENSITIVE)
    // «ص. بهرنگی», «آقای م. ن. دانش»: an initial does not end the sentence; nor does the number of a list («۱. …»)
    private val PERSIAN_INITIAL = Pattern.compile("(?:^|[\\s«(])(?:[ابپتثجچحخدذرزژسشصضطظعغفقکگلمنهی]|هـ)\\.$|^\\s*\\p{Nd}{1,2}\\.$")
    private const val CLAUSE_BREAKS = "،,؛;:—–"
    // no breath after these: they hold on to the next word
    private val HOLDS = "و یا که از به با در بر تا بی این آن هر هیچ یک چه نه اگر برای مثل همین همان چند بدون درباره جز خیلی بسیار می نمی دو سه چهار پنج شش هفت هشت نه ده صد هزار".split(' ').toHashSet()
    // a breath may come before these
    private val OPENS = "که ولی اما چون زیرا وقتی اگر از به با در بر برای مثل بدون تا یا".split(' ').toHashSet()
    // «پیش از», «پس از», «یکی از», «دم در»: these go with the small word after them
    private val WITH_NEXT = "پیش پس بعد قبل بیش کمتر بیشتر یکی بعضی بسیاری برخی خیلی کمی غیر دور نزدیک راجع نسبت علاوه بنا شروع دم پشت جلو جلوی لای کنار دو تا یک یکی همه رو روبه تو دست سر پا حتی نیز هم فقط تنها جز پر".split(' ').toHashSet()
    private val VERBS = "است بود شد کرد گفت داشت دارد زد رفت آمد داد دید گرفت ماند نشست شده کرده بوده داده زده رفته آمده بودند شدند کردند گفتند داشتند دارند زدند رفتند آمدند دادند دیدند گرفتند بودم شدم کردم گفتم داشتم دارم زدم رفتم آمدم دادم دیدم گرفتم بودیم شدیم کردیم گفتیم داشتیم داریم زدیم رفتیم آمدیم باشد باشند نیست نیستند هست هستند هستم هستیم کند کنند کنم کنیم شود شوند خواست توانست گذاشت انداخت برداشت افتاد ایستاد نبود نشد نکرد ندارد نداشت اند ایم اید ام".split(' ').toHashSet()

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
                    || INITIAL.matcher(text.substring(first, i + 1)).find() || PERSIAN_INITIAL.matcher(text.substring(first, i + 1)).find()) { i++; continue }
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

    private fun bare(w: String) = w.trim { it in "«»()[]\"'.,;:!?،؛…\u200c" }

    /** How good a place the space at `at` is for a breath: 0 none, 1 before a small word, 2 after «را», after a verb or before «که».
     *  Elsewhere the words belong together («درِ پارکِ شهر»), and cut apart the first is said without its «-e». */
    private fun joint(text: String, at: Int, from: Int, to: Int): Int {
        var a = at
        while (a > from && !Character.isWhitespace(text[a - 1])) a--
        var b = at
        while (b < to && Character.isWhitespace(text[b])) b++
        var c = b
        while (c < to && !Character.isWhitespace(text[c])) c++
        val last = bare(text.substring(a, at))
        val next = bare(text.substring(b, c))
        if (last.isEmpty() || next.isEmpty() || last in HOLDS || next == "را") return 0
        // (a verb after a verb, «گفته بود», and «شد» after its noun are one with what stands before them)
        if (next in VERBS || next.startsWith("می\u200c") || next.startsWith("نمی\u200c")) return 0
        if (last == "را" || last in VERBS || last.startsWith("می\u200c") || last.startsWith("نمی\u200c")) return 2
        if (next == "که") return if (last.endsWith("ی")) 2 else 0
        return if (next in OPENS && last !in WITH_NEXT) 1 else 0
    }

    /** With no breath in reach: before an «و», else between two words of which the first does not hold on to the next («نیروی | جاذبه»). */
    private fun forced(text: String, cur: Int, lo: Int, hi: Int, end: Int): Int {
        var best = -1
        var score = Int.MIN_VALUE
        for (i in max(lo, cur + 1)..min(hi, end - 1)) {
            if (!Character.isWhitespace(text[i]) || Character.isWhitespace(text[i - 1])) continue
            var a = i
            while (a > cur && !Character.isWhitespace(text[a - 1])) a--
            val words = text.substring(i, end).trimStart().split(' ', limit = 2)
            val last = bare(text.substring(a, i))
            val next = bare(words[0])
            if (last in HOLDS || next == "را" || next in VERBS) continue
            val held = last.endsWith("\u200cی") || last.endsWith("های") || last.endsWith("وی") || last.endsWith("ای") || last.endsWith("\u0650") || last.endsWith("\u0654") || last.endsWith("ۀ")
            val s = (if (next == "و") 60 else 0) - (if (held) 60 else 0) - (hi - i)
            if (s > score) { score = s; best = i }
        }
        return best
    }

    /** The best breath between `lo` and `hi`: the strongest, and of equals the nearest to `aim`; -1 when there is none. */
    private fun breath(text: String, p: Piece, cur: Int, lo: Int, hi: Int, aim: Int): Int {
        var best = -1
        var score = Int.MIN_VALUE
        for (i in max(lo, cur + 1)..min(hi, p.end - 1)) {
            if (!Character.isWhitespace(text[i]) || Character.isWhitespace(text[i - 1])) continue
            val j = joint(text, i, cur, p.end)
            if (j == 0) continue
            val s = 24 * j - abs(i - aim)
            if (s > score) { score = s; best = i }
        }
        return best
    }

    /** Splits long sentences at their own punctuation, and where that is too far away at a natural breath,
     *  so synthesis stays fast and pipelines evenly without cutting inside a group of words. */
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
            // No punctuation near: a breath after «را», after a verb or before a small word; at worst a little further on
            if (cut < 0) cut = breath(text, p, cur, minCut, limit, limit - 8)
            if (cut < 0) cut = breath(text, p, cur, limit, min(p.end - 14, cur + aheadMax + 50), limit)
            if (cut < 0) {
                if (p.end - cur <= aheadMax + 50) break
                cut = forced(text, cur, minCut, limit, p.end)
                if (cut < 0) {
                    cut = limit
                    while (cut > minCut && !Character.isWhitespace(text[cut])) cut--
                    if (cut <= minCut) cut = limit
                }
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
                var cut = breath(text, p, p.start, p.start + 20, min(p.end - 18, p.start + 74), p.start + 40)
                while (cut >= 0 && cut < p.end && Character.isWhitespace(text[cut])) cut++
                if (cut > p.start + 20 && cut < p.end && hasAlnum(text, p.start, cut) && hasAlnum(text, cut, p.end))
                    return listOf(Piece(text, p.start, cut), Piece(text, cut, p.end))
            }
        }
        return listOf(p)
    }

    /** A piece of one voice; no voice: the narrator's. `turn`: the speaker changes inside the sentence. */
    class Said(@JvmField val piece: Piece, @JvmField val voice: String?, @JvmField val turn: Boolean)
    /** Somebody's words in a paragraph (from the core, /api/speakers) */
    class Line(@JvmField val start: Int, @JvmField val end: Int, @JvmField val voice: String)

    /** A piece cut where the speaker changes (as `castCuts` in app.js); without `lines` it stays as it is. */
    fun cast(text: String, p: Piece, lines: List<Line>?): List<Said> {
        if (lines.isNullOrEmpty()) return listOf(Said(p, null, false))
        val out = ArrayList<Said>()
        var at = p.start
        fun add(to: Int, voice: String?) {
            if (hasAlnum(text, at, to)) out.add(Said(Piece(text, at, to), voice, at > p.start))
            at = to
        }
        for (l in lines) {
            if (l.end <= at || l.start >= p.end) continue
            if (l.start > at) add(l.start, null)
            add(min(l.end, p.end), l.voice)
        }
        if (at < p.end) add(p.end, null)
        return out
    }

    /** The story around a piece, as the page's own reader sends it (`nearText` in app.js): the three paragraphs before it and the one after.
     *  With it the core knows the tense of the story, and that a piece which stops at a breath is no whole sentence. */
    fun near(paras: List<String>, i: Int, start: Int, end: Int): Pair<String, String> {
        val before = (paras.subList(max(0, i - 3), i) + paras[i].substring(0, start)).joinToString("\n").takeLast(7000)
        val after = (listOf(paras[i].substring(end)) + paras.drop(i + 1).take(1)).joinToString("\n").take(1500)
        return Pair(before, after)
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
