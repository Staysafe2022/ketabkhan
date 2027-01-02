package org.khana.reader.ui

/**
 * Built-in Samad Behrangi & Friends shelf catalog (47 offline PDF books + 8 historical photos),
 * matching web/books/ and THIRD_PARTY_NOTICES.md.
 */
internal object ShelfCatalog {
    data class Book(val title: String, val file: String, val pages: Int, val note: String)
    data class Photo(val file: String, val desc: String, val title: String = "", val caption: String = "")

    val SAMAD_GROUPS: List<Pair<String, List<Book>>> = listOf(
        "۱۳۳۸" to listOf(
            Book("عادت", "samad-14.pdf", 7, "زمستان ۱۳۳۸"),
        ),
        "۱۳۴۰" to listOf(
            Book("تلخون", "samad-12.pdf", 25, "اردیبهشت ۱۳۴۰"),
            Book("نامه به اداره‌ی فرهنگ آذرشهر", "samad-39.pdf", 5, "اسفند ۱۳۴۰"),
        ),
        "۱۳۴۱" to listOf(
            Book("کلاغ سیاهه", "samad-41.pdf", 43, "ترجمه با بهروز دهقانی، ۱۳۴۱"),
        ),
        "۱۳۴۲" to listOf(
            Book("بی‌نام", "samad-13.pdf", 12, "اردیبهشت ۱۳۴۲"),
            Book("پاره‌پاره", "samad-44.pdf", 107, "گردآوری، ترجمه از ترکی، ۱۳۴۲"),
        ),
        "۱۳۴۴" to listOf(
            Book("افسانه‌های آذربایجان، جلد اول", "samad-35.pdf", 201, "اردیبهشت ۱۳۴۴"),
            Book("قصه‌ی آه", "samad-16.pdf", 10, "۱۳۴۴"),
            Book("آدی و بودی", "samad-17.pdf", 9, "۱۳۴۴"),
            Book("گرگ و گوسفند", "samad-20.pdf", 2, "۱۳۴۴"),
            Book("موش گرسنه", "samad-21.pdf", 4, "۱۳۴۴"),
            Book("دیداری از روستاها", "samad-31.pdf", 32, "خرداد و تیر ۱۳۴۴"),
            Book("کندوکاو در مسائل تربیتی ایران", "samad-33.pdf", 116, "تابستان ۱۳۴۴"),
            Book("اولدوز و کلاغ‌ها", "samad-02.pdf", 64, "پاییز ۱۳۴۴"),
            Book("سه مقاله درباره‌ی دستور زبان", "samad-28.pdf", 20, "۱۳۴۱ تا ۱۳۴۴"),
            Book("رنگین‌کمان", "samad-42.pdf", 14, "۱۳۴۳ تا ۱۳۴۴"),
        ),
        "۱۳۴۵" to listOf(
            Book("سخنی درباره‌ی درس تاریخ", "samad-29.pdf", 17, "اردیبهشت ۱۳۴۵"),
            Book("کچل کفترباز", "samad-04.pdf", 22, "۱۳۴۵"),
            Book("متل‌ها و چیستان‌ها", "samad-43.pdf", 57, "با بهروز دهقانی، ترجمه از ترکی، ۱۳۴۵"),
        ),
        "۱۳۴۶" to listOf(
            Book("اولدوز و عروسک سخنگو", "samad-03.pdf", 53, "پاییز ۱۳۴۶"),
            Book("پسرک لبوفروش", "samad-05.pdf", 9, "آذر ۱۳۴۶"),
            Book("افسانه‌ی محبت", "samad-24.pdf", 16, "زمستان ۱۳۴۶"),
            Book("ماهی سیاه کوچولو", "samad-01.pdf", 24, "زمستان ۱۳۴۶"),
        ),
        "۱۳۴۷" to listOf(
            Book("نامه به ایرج افشار", "samad-40.pdf", 2, "احتمالاً فروردین ۱۳۴۷"),
            Book("افسانه‌های آذربایجان، جلد دوم", "samad-36.pdf", 217, "اردیبهشت ۱۳۴۷"),
            Book("به‌دنبال فلک", "samad-18.pdf", 5, "۱۳۴۷"),
            Book("بز ریش‌سفید", "samad-19.pdf", 6, "۱۳۴۷"),
            Book("ادبیات کودکان", "samad-11.pdf", 5, "اردیبهشت ۱۳۴۷"),
            Book("پوست نارنج", "samad-15.pdf", 10, "مرداد ۱۳۴۷"),
            Book("یک هلو و هزار هلو", "samad-22.pdf", 25, "تابستان ۱۳۴۷"),
            Book("۲۴ ساعت در خواب و بیداری", "samad-23.pdf", 48, "تابستان ۱۳۴۷"),
            Book("کوراوغلو و کچل‌حمزه", "samad-06.pdf", 57, "تابستان ۱۳۴۷"),
            Book("نیشخندها و ریشخندها", "samad-27.pdf", 35, "۱۳۴۳ تا ۱۳۴۷"),
            Book("چند حرف درباره‌ی شناخت", "samad-25.pdf", 39, "۱۳۴۴ تا ۱۳۴۷"),
            Book("هنر و ادبیات", "samad-26.pdf", 85, "۱۳۴۴ تا ۱۳۴۷"),
            Book("نامه‌های صمد بهرنگی", "samad-37.pdf", 144, "نامه‌ها تا ۱۳۴۷"),
            Book("آذربایجان در جنبش مشروطه", "samad-32.pdf", 28, "چاپ آذر ۱۳۴۷"),
        ),
        "تاریخ نوشتن معلوم نیست" to listOf(
            Book("سرگذشت دومرول دیوانه‌سر", "samad-07.pdf", 18, "چاپ ۱۳۴۸"),
            Book("پیرزن و جوجه طلایی‌اش", "samad-08.pdf", 6, "چاپ ۱۳۴۸"),
            Book("دو گربه روی دیوار", "samad-09.pdf", 5, "چاپ ۱۳۴۸"),
            Book("سرگذشت دانه‌ی برف", "samad-10.pdf", 4, "چاپ ۱۳۴۸"),
            Book("مجموعه مقاله‌ها (اسکن)", "samad-34.pdf", 306, "چاپ تیر ۱۳۴۸"),
            Book("شش مقاله درباره‌ی شناخت و تاریخ", "samad-30.pdf", 110, "گزیده، بی‌تاریخ"),
            Book("مزارات متبرکه‌ی تبریز", "samad-38.pdf", 12, "با بهروز دهقانی"),
        ),
    )

    val FRIEND_GROUPS: List<Pair<String, List<Book>>> = listOf(
        "بهروز دهقانی" to listOf(
            Book("ملخ‌ها", "friend-01.pdf", 39, "بهروز دهقانی"),
            Book("مقاله‌ها و نقدها", "friend-02.pdf", 24, "بهروز دهقانی"),
        ),
        "درباره‌ی صمد" to listOf(
            Book("سالشمار صمد بهرنگی", "friend-03.pdf", 8, "گردآورنده: داریوش آزادی"),
        ),
    )

    val ALL_BOOKS: List<Book> = SAMAD_GROUPS.flatMap { it.second } + FRIEND_GROUPS.flatMap { it.second }

    fun findByFile(file: String): Book? = ALL_BOOKS.firstOrNull { it.file == file }

    /** Canonical `b<base36>` key matching Rust `recent_key()` so bookmarks & notes work on both shelf and user books. */
    fun marksKey(bookKey: String): String {
        if (bookKey.length in 2..12 && bookKey.startsWith('b') && bookKey.substring(1).all { it in '0'..'9' || it in 'a'..'z' }) {
            return bookKey
        }
        if (bookKey.isEmpty()) return ""
        var h = 2166136261L
        for (c in bookKey) {
            h = h xor c.code.toLong()
            h = (h * 16777619L) and 0xFFFFFFFFL
        }
        return "b" + h.toString(36)
    }

    val PHOTOS: List<Photo> = listOf(
        Photo("photo-1.jpg", "مردی با عینک، کلاه بافتنی و شال‌گردن بلند که می‌خندد، کنار پسربچه‌ای با موی فرفری"),
        Photo("photo-2.jpg", "مردی با عینک، کلاه زمستانی و شال‌گردن"),
        Photo("photo-3.jpg", "معلمی کنار شاگردانش که پای دیوار نشسته‌اند و کتاب می‌خوانند", "آخیرجان، ۱۳۴۴", "روی عکس نوشته شده که هدیه‌ی دانش‌آموزان آخیرجان به گوهرمراد است؛ امضا: «معلم مربوطه، صمد»."),
        Photo("photo-4.jpg", "سه مرد و گروهی پسربچه جلو پنجره‌ی یک ساختمان"),
        Photo("photo-5.jpg", "کلاس درس: دو پسربچه پشت میز، جلو تخته‌سیاه، و دو مرد پشت میز کنارشان"),
        Photo("photo-6.jpg", "مردی با عینک و سبیل کنار گروهی پسر، روی صندلی‌های چوبی در آفتاب", "آخیرجان، آذر ۱۳۴۴", "زیر عکس چاپ شده: «صمد با بچه‌های آخیرجان، آذر ۴۴»."),
        Photo("photo-7.jpg", "مردی جوان با عینک و سبیل"),
        Photo("photo-8.jpg", "مردی جوان با سبیل، کت پشمی و پیراهن سفید"),
    )
}
