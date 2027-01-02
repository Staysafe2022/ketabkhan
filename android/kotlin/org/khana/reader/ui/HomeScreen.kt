package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.CheckBox
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.io.File
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONObject

/**
 * Native Kotlin Home & Library Shelf screen:
 *  - Open File (SAF picker), Type/Paste Text (Persian & Finglish), My Files, Listening Playlist, Settings, Lock Now
 *  - Recent Books (with offline encrypted copies)
 *  - Samad Behrangi & Friends 47-book built-in shelf with instant search & historical photo gallery
 */
internal class HomeScreen(
    private val ctx: Context,
    private val theme: Theme,
    private val core: CoreClient,
    private val onPickFile: () -> Unit,
    private val onOpenTyped: (title: String, text: String, finglish: Boolean) -> Unit,
    private val onOpenShelfBook: (ShelfCatalog.Book) -> Unit,
    private val onOpenRecentKey: (key: String, name: String, page: Int) -> Unit,
    private val onAddToPlaylist: (key: String, name: String) -> Unit,
    private val onOpenMyFiles: () -> Unit,
    private val onOpenPlaylist: () -> Unit,
    private val onOpenSpeechPractice: () -> Unit,
    private val onOpenSettings: () -> Unit,
    private val onLockNow: () -> Unit,
) {
    private var shelfListContainer: LinearLayout? = null
    private var recentContainer: LinearLayout? = null
    private var filterText = ""
    private var settingsObj: JSONObject = JSONObject()
    private var recentCopyKeys: Set<String> = emptySet()

    fun buildView(settings: JSONObject, lockEnabled: Boolean, availableRecentKeys: Set<String>): View {
        settingsObj = settings
        recentCopyKeys = availableRecentKeys
        val root = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.bg)
        }

        // Top bar
        val topBar = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(theme.surface)
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(10))
        }
        val title = theme.label(ctx, "کتاب‌خوان", 20f, boldText = true)
        topBar.addView(title, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        if (lockEnabled) {
            val lockBtn = theme.button(ctx, "قفل") { onLockNow() }
            topBar.addView(lockBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                marginStart = theme.dp(6)
            })
        }
        val settingsBtn = theme.button(ctx, "تنظیمات") { onOpenSettings() }
        topBar.addView(settingsBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            marginStart = theme.dp(6)
        })
        root.addView(topBar)
        root.addView(View(ctx).apply {
            setBackgroundColor(theme.border)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(1))
        })

        val scroll = ScrollView(ctx).apply {
            theme.rtl(this)
            isVerticalScrollBarEnabled = false
        }
        val content = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(12), theme.dp(14), theme.dp(24))
        }

        // Primary action card
        val actionCard = theme.card(ctx)
        actionCard.addView(theme.label(ctx, "خواندن آفلاین، خصوصی و امن", 16f, boldText = true))
        actionCard.addView(theme.label(ctx, "PDF، EPUB، Word، عکس، متن و ۴۷ کتاب صمد بهرنگی — ۱۰۰٪ بدون اینترنت", 13f, muted = true).apply {
            setPadding(0, theme.dp(4), 0, theme.dp(12))
        })

        val row1 = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val openFileBtn = theme.button(ctx, "باز کردن فایل", primary = true) { onPickFile() }
        val pasteBtn = theme.button(ctx, "نوشتن / چسباندن متن") { showTypeDialog() }
        row1.addView(openFileBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        row1.addView(pasteBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(6) })
        actionCard.addView(row1)

        val row2 = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val filesBtn = theme.button(ctx, "فایل‌های من") { onOpenMyFiles() }
        val playBtn = theme.button(ctx, "فهرست شنیدن") { onOpenPlaylist() }
        val practiceBtn = theme.button(ctx, "تمرین گفتار") { onOpenSpeechPractice() }
        row2.addView(filesBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        row2.addView(playBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2); marginEnd = theme.dp(2) })
        row2.addView(practiceBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(4) })
        actionCard.addView(row2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(8)
        })
        content.addView(actionCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(14)
        })

        // Recent books section
        val recBox = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
        }
        recentContainer = recBox
        populateRecents()
        content.addView(recBox)

        // Built-in shelf header + photos button + search
        val shelfHeader = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, theme.dp(8), 0, theme.dp(8))
        }
        shelfHeader.addView(theme.label(ctx, "طاقچه‌ی صمد بهرنگی و دوستان (۴۷ کتاب)", 17f, boldText = true),
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        shelfHeader.addView(theme.button(ctx, "عکس‌ها") { showPhotoGallery() })
        content.addView(shelfHeader)

        val searchInput = theme.secureInput(ctx, "جستجو در نام کتاب‌ها…")
        searchInput.setText(filterText)
        searchInput.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                filterText = s?.toString()?.trim() ?: ""
                populateShelf()
            }
        })
        content.addView(searchInput, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })

        val listBox = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
        }
        shelfListContainer = listBox
        populateShelf()
        content.addView(listBox)

        scroll.addView(content)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        return root
    }

    private fun populateRecents() {
        val box = recentContainer ?: return
        box.removeAllViews()
        val recent = settingsObj.optJSONObject("recent") ?: return
        data class Entry(val key: String, val name: String, val page: Int, val pages: Int, val at: Long, val hasCopy: Boolean)
        val items = ArrayList<Entry>()
        val keys = recent.keys()
        while (keys.hasNext()) {
            val k = keys.next()
            val obj = recent.optJSONObject(k) ?: continue
            val name = obj.optString("n").ifEmpty { continue }
            val page = obj.optInt("p", 1).coerceAtLeast(1)
            val pages = obj.optInt("pages", 0)
            val at = obj.optLong("t", 0L)
            val isShelf = ShelfCatalog.findByFile(k) != null
            val hasCopy = isShelf || k in recentCopyKeys
            if (hasCopy) items.add(Entry(k, name, page, pages, at, hasCopy))
        }
        if (items.isEmpty()) return
        items.sortByDescending { it.at }
        box.addView(theme.label(ctx, "کتاب‌های اخیر", 16f, boldText = true).apply {
            setPadding(0, theme.dp(4), 0, theme.dp(8))
        })
        for (item in items.take(8)) {
            val card = theme.card(ctx)
            val row = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val info = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.VERTICAL
            }
            info.addView(theme.label(ctx, item.name.substringBeforeLast('.').ifEmpty { item.name }, 15f, boldText = true))
            val subText = if (item.pages > 0) "صفحه‌ی ${Theme.faDigits(item.page)} از ${Theme.faDigits(item.pages)}"
            else "صفحه‌ی ${Theme.faDigits(item.page)}"
            info.addView(theme.label(ctx, subText, 12f, muted = true))
            row.addView(info, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            row.addView(theme.button(ctx, "ادامه", primary = true) {
                val shelfBook = ShelfCatalog.findByFile(item.key)
                if (shelfBook != null) onOpenShelfBook(shelfBook)
                else onOpenRecentKey(item.key, item.name, item.page)
            })
            card.addView(row)
            box.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(8)
            })
        }
    }

    private fun populateShelf() {
        val box = shelfListContainer ?: return
        box.removeAllViews()
        val q = filterText.lowercase(Locale.ROOT)
        fun addGroups(heading: String, groups: List<Pair<String, List<ShelfCatalog.Book>>>) {
            val matched = groups.map { (g, books) ->
                g to books.filter { q.isEmpty() || it.title.lowercase(Locale.ROOT).contains(q) || it.note.lowercase(Locale.ROOT).contains(q) || g.contains(q) }
            }.filter { it.second.isNotEmpty() }
            if (matched.isEmpty()) return
            box.addView(theme.label(ctx, heading, 15f, boldText = true, muted = true).apply {
                setPadding(0, theme.dp(10), 0, theme.dp(6))
            })
            for ((year, books) in matched) {
                box.addView(theme.label(ctx, year, 13f, boldText = true, muted = true).apply {
                    setPadding(0, theme.dp(6), 0, theme.dp(4))
                })
                for (b in books) {
                    val card = theme.card(ctx)
                    val row = LinearLayout(ctx).apply {
                        theme.rtl(this)
                        orientation = LinearLayout.HORIZONTAL
                        gravity = Gravity.CENTER_VERTICAL
                    }
                    val col = LinearLayout(ctx).apply {
                        theme.rtl(this)
                        orientation = LinearLayout.VERTICAL
                    }
                    col.addView(theme.label(ctx, b.title, 15f, boldText = true))
                    col.addView(theme.label(ctx, "${b.note} · ${Theme.faDigits(b.pages)} صفحه", 12f, muted = true))
                    row.addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
                    val addPl = theme.button(ctx, "+ فهرست") { onAddToPlaylist(b.file, b.title) }
                    val openBtn = theme.button(ctx, "باز کن", primary = true) { onOpenShelfBook(b) }
                    row.addView(addPl, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(6) })
                    row.addView(openBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(6) })
                    card.addView(row)
                    card.setOnClickListener { onOpenShelfBook(b) }
                    box.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                        bottomMargin = theme.dp(8)
                    })
                }
            }
        }
        addGroups("آثار صمد بهرنگی", ShelfCatalog.SAMAD_GROUPS)
        addGroups("آثار دوستان و سالشمار", ShelfCatalog.FRIEND_GROUPS)
    }

    private fun showTypeDialog() {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(8))
        }
        val titleIn = theme.secureInput(ctx, "عنوان متن (اختیاری)")
        val textIn = theme.secureInput(ctx, "متن فارسی یا فینگلیش را اینجا بنویسید یا بچسبانید…", multiline = true).apply {
            minLines = 6
            maxLines = 12
        }
        val fgCheck = CheckBox(ctx).apply {
            theme.rtl(this)
            text = "متن فینگلیش است (تبدیل به خوانش فارسی)"
            setTextColor(theme.ink)
            typeface = theme.regular
        }
        box.addView(titleIn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        box.addView(textIn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        box.addView(fgCheck)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("نوشتن یا چسباندن متن")
                .setView(box)
                .setPositiveButton("باز کن") { _, _ ->
                    val txt = textIn.text.toString().trim()
                    val title = titleIn.text.toString().trim().ifEmpty { "متن تایپ‌شده" }
                    val fg = fgCheck.isChecked
                    titleIn.setText("")
                    textIn.setText("")
                    if (txt.isNotEmpty()) onOpenTyped(title, txt, fg)
                }
                .setNegativeButton("لغو", null),
            onDismiss = {
                titleIn.setText("")
                textIn.setText("")
            },
        )
    }

    private fun showPhotoGallery() {
        val webDir = File(ctx.filesDir, "app/web")
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(14))
        }
        val row = HorizontalScrollView(ctx).apply { theme.rtl(this) }
        val strip = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val largeImg = ImageView(ctx).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            adjustViewBounds = true
        }
        val capTitle = theme.label(ctx, "", 15f, boldText = true).apply { setPadding(0, theme.dp(8), 0, theme.dp(2)) }
        val capBody = theme.label(ctx, "", 13f, muted = true)

        val ui = Handler(Looper.getMainLooper())
        val photoGen = AtomicInteger(0)
        var open = true

        fun showPhoto(p: ShelfCatalog.Photo) {
            capTitle.text = p.title.ifEmpty { "عکس تاریخی صمد بهرنگی" }
            capBody.text = p.caption.ifEmpty { p.desc }
            largeImg.contentDescription = p.desc
            val f = File(webDir, p.file)
            if (!f.isFile) return
            val gen = photoGen.incrementAndGet()
            core.runBg {
                val bmp = try {
                    BitmapFactory.decodeFile(f.path, BitmapFactory.Options().apply { inSampleSize = 1 })
                } catch (_: OutOfMemoryError) {
                    null
                }
                if (bmp == null) return@runBg
                ui.post {
                    if (!open || photoGen.get() != gen) {
                        bmp.recycle()
                        return@post
                    }
                    largeImg.setImageBitmap(bmp)
                }
            }
        }

        for (p in ShelfCatalog.PHOTOS) {
            val f = File(webDir, p.file)
            if (!f.isFile) continue
            val thumb = ImageView(ctx).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                contentDescription = p.desc
                setBackgroundColor(theme.surfaceAlt)
                setOnClickListener { showPhoto(p) }
            }
            core.runBg {
                val bmp = try {
                    BitmapFactory.decodeFile(f.path, BitmapFactory.Options().apply { inSampleSize = 4 })
                } catch (_: OutOfMemoryError) {
                    null
                }
                if (bmp == null) return@runBg
                ui.post {
                    if (!open) bmp.recycle()
                    else thumb.setImageBitmap(bmp)
                }
            }
            strip.addView(thumb, LinearLayout.LayoutParams(theme.dp(76), theme.dp(76)).apply { marginEnd = theme.dp(8) })
        }
        row.addView(strip)
        col.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(12) })
        col.addView(largeImg, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(260)))
        col.addView(capTitle)
        col.addView(capBody)
        scroll.addView(col)
        ShelfCatalog.PHOTOS.firstOrNull()?.let { showPhoto(it) }

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("عکس‌های طاقچه")
                .setView(scroll)
                .setPositiveButton("بستن", null),
            onDismiss = {
                open = false
                largeImg.setImageBitmap(null)
            },
        )
    }
}
