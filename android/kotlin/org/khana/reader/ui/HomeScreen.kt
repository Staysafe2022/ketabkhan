package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.Bitmap
import android.graphics.drawable.GradientDrawable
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
import java.io.File
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONObject

/**
 * Native Kotlin Home & Library Shelf screen:
 *  - Top bar with Ketab Khan emblem («درباره‌ی کتاب‌خوان»), «راهنما», «تنظیمات», and «قفل»
 *  - Illustrated Samad & children classroom start hero with interactive Little Black Fish quote & «چند کلمه از اولدوز»
 *  - Open File (SAF), Type/Paste Text (Persian & Finglish), My Files, Listening List, Speech Practice, and Guide CTA
 *  - Recent Books (with offline encrypted copies)
 *  - Samad Behrangi portrait + inline 8-photo historical strip + 47-book built-in shelf with instant search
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
    private val onOpenGuide: () -> Unit,
    private val onOpenAbout: () -> Unit,
    private val onOpenOlduzBio: () -> Unit,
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
        val ui = Handler(Looper.getMainLooper())
        val alive = AtomicBoolean(true)
        val ownedBitmaps = ArrayList<Bitmap>()
        val ownedViews = ArrayList<ImageView>()
        val webDir = File(ctx.filesDir, "app/web")

        fun loadImageAsync(target: ImageView, file: File, maxWidthPx: Int) {
            if (!file.isFile) return
            ownedViews.add(target)
            core.runBg {
                val bmp = GuideAndAboutDialogs.decodeSafeBitmap(file, maxWidthPx) ?: return@runBg
                ui.post {
                    if (!alive.get()) {
                        bmp.recycle()
                        return@post
                    }
                    ownedBitmaps.add(bmp)
                    target.setImageBitmap(bmp)
                }
            }
        }

        val root = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.bg)
            addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
                override fun onViewAttachedToWindow(v: View) {}
                override fun onViewDetachedFromWindow(v: View) {
                    alive.set(false)
                    for (iv in ownedViews) iv.setImageBitmap(null)
                    ownedViews.clear()
                    for (b in ownedBitmaps) if (!b.isRecycled) b.recycle()
                    ownedBitmaps.clear()
                }
            })
        }

        // Top bar: brand emblem -> «درباره‌ی کتاب‌خوان», title, «درباره», «راهنما», «تنظیمات», optional «قفل»
        val topBar = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(theme.surface)
            setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(8))
        }
        val brandBox = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            contentDescription = "درباره‌ی کتاب‌خوان"
            setOnClickListener { onOpenAbout() }
        }
        val brandFile = File(webDir, "brand-icon.png")
        if (brandFile.isFile) {
            val brandImg = ImageView(ctx).apply {
                scaleType = ImageView.ScaleType.FIT_CENTER
                contentDescription = "درباره‌ی کتاب‌خوان"
            }
            loadImageAsync(brandImg, brandFile, theme.dp(40))
            brandBox.addView(brandImg, LinearLayout.LayoutParams(theme.dp(34), theme.dp(34)).apply {
                marginEnd = theme.dp(8)
            })
        }
        brandBox.addView(theme.label(ctx, "کتاب‌خوان", 19f, boldText = true))
        topBar.addView(brandBox, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        val guideBtn = theme.button(ctx, "راهنما") { onOpenGuide() }
        val settingsBtn = theme.button(ctx, "تنظیمات") { onOpenSettings() }
        topBar.addView(guideBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            marginStart = theme.dp(6)
        })
        if (lockEnabled) {
            val lockBtn = theme.button(ctx, "قفل") { onLockNow() }
            topBar.addView(lockBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                marginStart = theme.dp(6)
            })
        }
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

        // 1. Recent books first if returning reader has recent copies
        val recBox = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
        }
        recentContainer = recBox
        populateRecents()
        content.addView(recBox)

        // 2. Start-page Samad & Children classroom illustration hero + Little Black Fish quote + Olduz blackboard
        val heroFile = File(webDir, "welcome-illustrated-clean.jpg")
        val heroCard = theme.card(ctx)
        if (heroFile.isFile) {
            val screenW = ctx.resources.displayMetrics.widthPixels.coerceAtLeast(720)
            val quoteView = theme.label(
                ctx,
                "«البته اگر یک وقتی ناچار با مرگ روبه‌رو شوم که می‌شوم، مهم نیست؛ مهم این است که زندگی یا مرگ من چه اثری در زندگی دیگران داشته باشد.»\n— ماهی سیاه کوچولو",
                13.5f,
            ).apply {
                visibility = View.GONE
                setLineSpacing(0f, 1.42f)
                setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(8))
                background = GradientDrawable().apply {
                    setColor(theme.surfaceAlt)
                    cornerRadius = theme.dp(10).toFloat()
                    setStroke(theme.dp(1), theme.border)
                }
            }
            val heroImg = ImageView(ctx).apply {
                scaleType = ImageView.ScaleType.FIT_CENTER
                adjustViewBounds = true
                contentDescription = "تصویر کلاسی در یک خانه‌ی روستایی: صمد بهرنگی و بچه‌ها روی فرش، تخته‌سیاه اولدوز و ماهی سیاه کوچولو؛ برای دیدن جمله‌ی ماهی سیاه کوچولو لمس کنید"
                background = theme.rounded(theme.surfaceAlt, 10, theme.border, 1)
                clipToOutline = true
                setOnClickListener {
                    quoteView.visibility = if (quoteView.visibility == View.VISIBLE) View.GONE else View.VISIBLE
                }
            }
            loadImageAsync(heroImg, heroFile, screenW)
            heroCard.addView(heroImg, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            heroCard.addView(quoteView, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = theme.dp(8)
            })
            val heroButtons = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.HORIZONTAL
            }
            val olduzBtn = theme.button(ctx, "چند کلمه از «اولدوز»") { onOpenOlduzBio() }
            val photosBtn = theme.button(ctx, "عکس‌های صمد و بچه‌ها") { showPhotoGallery(0) }
            heroButtons.addView(olduzBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
            heroButtons.addView(photosBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(4) })
            heroCard.addView(heroButtons, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = theme.dp(8)
            })
            content.addView(heroCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(12)
            })
        }

        // 3. Primary Welcome & Action Card
        val actionCard = theme.card(ctx)
        actionCard.addView(theme.label(ctx, "وقت مطالعه ندارید یا تهیه‌ی کتاب برایتان دشوار است؟ شما تنها نیستید.", 16f, boldText = true).apply {
            setLineSpacing(0f, 1.35f)
        })
        actionCard.addView(theme.label(ctx, "کتاب، نوشته یا عکسِ یک صفحه را انتخاب کنید. کتاب‌خوان متن فارسی را برایتان می‌خواند.", 13.5f, muted = true).apply {
            setLineSpacing(0f, 1.35f)
            setPadding(0, theme.dp(4), 0, theme.dp(12))
        })

        val row1 = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val openFileBtn = theme.button(ctx, "انتخاب متن برای خواندن", primary = true) { onPickFile() }
        val pasteBtn = theme.button(ctx, "نوشتن متن") { showTypeDialog() }
        row1.addView(openFileBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.25f).apply { marginEnd = theme.dp(5) })
        row1.addView(pasteBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.85f).apply { marginStart = theme.dp(5) })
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

        actionCard.addView(theme.label(ctx, "بدون اینترنت؛ فقط روی همین دستگاه · PDF، Word، EPUB، TXT و عکس صفحه", 12.5f, muted = true).apply {
            setPadding(0, theme.dp(10), 0, theme.dp(8))
        })

        val row3 = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val welcomeHelpBtn = theme.button(ctx, "اولین بار است؟ راهنما را ببینید") { onOpenGuide() }
        val welcomeAboutBtn = theme.button(ctx, "درباره‌ی کتاب‌خوان") { onOpenAbout() }
        row3.addView(welcomeHelpBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.35f).apply { marginEnd = theme.dp(4) })
        row3.addView(welcomeAboutBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.9f).apply { marginStart = theme.dp(4) })
        actionCard.addView(row3)

        content.addView(actionCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(14)
        })

        // 4. Built-in Samad Behrangi shelf header + portrait + inline historical photo strip (starting with Samad & curly-haired child)
        val shelfHeader = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, theme.dp(4), 0, theme.dp(8))
        }
        val samadPortraitFile = File(webDir, "samad-photo.jpg")
        if (samadPortraitFile.isFile) {
            val portrait = ImageView(ctx).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                contentDescription = "عکس صمد بهرنگی (۱۳۱۸ تا ۱۳۴۷)"
                background = theme.rounded(theme.surfaceAlt, 8, theme.border, 1)
                clipToOutline = true
                setOnClickListener { showPhotoGallery(0) }
            }
            loadImageAsync(portrait, samadPortraitFile, theme.dp(72))
            shelfHeader.addView(portrait, LinearLayout.LayoutParams(theme.dp(50), theme.dp(66)).apply {
                marginEnd = theme.dp(10)
            })
        }
        val shelfTitleCol = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
        }
        shelfTitleCol.addView(theme.label(ctx, "طاقچه‌ی صمد بهرنگی و دوستان (۴۷ کتاب)", 16.5f, boldText = true))
        shelfTitleCol.addView(theme.label(ctx, "صمد بهرنگی · ۱۳۱۸ – ۱۳۴۷ · به ترتیب زمانی از قدیمی به تازه", 12.5f, muted = true))
        shelfHeader.addView(shelfTitleCol, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        content.addView(shelfHeader)

        // Inline horizontal strip of all 8 Samad & children historical photos (photo-1.jpg first!)
        val photoStripScroll = HorizontalScrollView(ctx).apply {
            theme.rtl(this)
            isHorizontalScrollBarEnabled = false
        }
        val photoStrip = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        var shownThumbs = 0
        for ((idx, p) in ShelfCatalog.PHOTOS.withIndex()) {
            val f = File(webDir, p.file)
            if (!f.isFile) continue
            shownThumbs++
            val thumb = ImageView(ctx).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                contentDescription = p.desc
                background = theme.rounded(theme.surfaceAlt, 10, theme.border, 1)
                clipToOutline = true
                setOnClickListener { showPhotoGallery(idx) }
            }
            loadImageAsync(thumb, f, theme.dp(104))
            photoStrip.addView(thumb, LinearLayout.LayoutParams(theme.dp(88), theme.dp(88)).apply {
                marginEnd = theme.dp(8)
            })
        }
        if (shownThumbs > 0) {
            photoStripScroll.addView(photoStrip)
            content.addView(photoStripScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(10)
            })
        }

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
        box.addView(theme.label(ctx, "ادامه‌ی خواندن · کتاب‌های اخیر", 16f, boldText = true).apply {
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
        addGroups("آثار دوستان صمد، و درباره‌ی او", ShelfCatalog.FRIEND_GROUPS)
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

    private fun showPhotoGallery(startIndex: Int = 0) {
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
        var currentLarge: Bitmap? = null
        val thumbBitmaps = ArrayList<Bitmap>()
        val thumbViews = ArrayList<ImageView>()
        val screenW = ctx.resources.displayMetrics.widthPixels.coerceAtLeast(720)

        fun showPhoto(p: ShelfCatalog.Photo) {
            capTitle.text = p.title.ifEmpty { "عکس تاریخی صمد بهرنگی" }
            capBody.text = p.caption.ifEmpty { p.desc }
            largeImg.contentDescription = p.desc
            val f = File(webDir, p.file)
            if (!f.isFile) return
            val gen = photoGen.incrementAndGet()
            core.runBg {
                val bmp = GuideAndAboutDialogs.decodeSafeBitmap(f, screenW) ?: return@runBg
                ui.post {
                    if (!open || photoGen.get() != gen) {
                        bmp.recycle()
                        return@post
                    }
                    val prev = currentLarge
                    currentLarge = bmp
                    largeImg.setImageBitmap(bmp)
                    if (prev != null && !prev.isRecycled) prev.recycle()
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
            thumbViews.add(thumb)
            core.runBg {
                val bmp = GuideAndAboutDialogs.decodeSafeBitmap(f, theme.dp(96)) ?: return@runBg
                ui.post {
                    if (!open) bmp.recycle()
                    else {
                        thumbBitmaps.add(bmp)
                        thumb.setImageBitmap(bmp)
                    }
                }
            }
            strip.addView(thumb, LinearLayout.LayoutParams(theme.dp(76), theme.dp(76)).apply { marginEnd = theme.dp(8) })
        }
        row.addView(strip)
        col.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(12) })
        col.addView(largeImg, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(280)))
        col.addView(capTitle)
        col.addView(capBody)
        scroll.addView(col)
        val initial = ShelfCatalog.PHOTOS.getOrNull(startIndex) ?: ShelfCatalog.PHOTOS.firstOrNull()
        initial?.let { showPhoto(it) }

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("عکس‌های صمد بهرنگی و بچه‌ها")
                .setView(scroll)
                .setPositiveButton("بستن", null),
            onDismiss = {
                open = false
                largeImg.setImageBitmap(null)
                currentLarge?.let { if (!it.isRecycled) it.recycle() }
                currentLarge = null
                for (tv in thumbViews) tv.setImageBitmap(null)
                thumbViews.clear()
                for (tb in thumbBitmaps) if (!tb.isRecycled) tb.recycle()
                thumbBitmaps.clear()
            },
        )
    }
}
