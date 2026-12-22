package app.moreader.data.library

import java.util.Locale

/*
 * The name an author is filed under, surname first ("Miller, Madeline"): the server's `domain::author::author_sort`,
 * for the books the server does not name so (those on the phone). `fixtures/author_sort.json` holds the examples both
 * are tested with. No Android, no IO.
 */

/** Generational suffixes that go after the given names. */
private val SUFFIXES =
    setOf(
        "jr",
        "sr",
        "ii",
        "iii",
        "iv",
        "phd",
        "md",
        "esq",
    )

/** Portuguese ones, which belong to the surname ("Melo Neto, João Cabral de"). */
private val KINSHIP =
    setOf(
        "filho",
        "neto",
        "júnior",
        "junior",
        "sobrinho",
    )

/** Particles that, written with a capital, begin the surname ("Le Guin"). */
private val PARTICLES =
    setOf(
        "le",
        "la",
        "van",
        "von",
        "der",
        "den",
        "di",
        "du",
        "de",
        "del",
        "della",
        "el",
        "st",
        "san",
    )

/** Words that say a name is not a person's. */
private val ORGANISATION =
    setOf(
        "inc",
        "ltd",
        "llc",
        "gmbh",
        "company",
        "corporation",
        "university",
        "universidade",
        "institute",
        "instituto",
        "society",
        "sociedade",
        "association",
        "associação",
        "foundation",
        "fundação",
        "editora",
        "publishing",
        "publishers",
        "editions",
        "staff",
        "team",
        "studios",
        "collective",
        "coletivo",
        "council",
        "conselho",
        "ministry",
        "ministério",
        "department",
        "committee",
        "library",
        "museum",
        "museu",
        "magazine",
        "authors",
        "autores",
        "various",
        "vários",
        "anonymous",
    )

/** A word without its full stops and in lower case. */
private fun bare(word: String): String = word.filter { it != '.' }.lowercase(Locale.ROOT)

private fun isLatin(c: Int): Boolean =
    c in 'a'.code..'z'.code || c in 'A'.code..'Z'.code || c in 0xC0..0x24F || c in 0x1E00..0x1EFF

private val SPACES = Regex("\\s+")

/**
 * The sort name of an author. Single names, organisations, names in other scripts and names already written surname
 * first are returned as they are (with their spacing tidied).
 */
fun authorSort(name: String): String {
    val words = name.split(SPACES).filter { it.isNotEmpty() }
    val tidy = words.joinToString(" ")
    if (tidy.codePoints().anyMatch { Character.isAlphabetic(it) && !isLatin(it) }) return tidy
    // "Martin Luther King, Jr." is filed by surname; "Miller, Madeline" already is.
    val comma = tidy.indexOf(',')
    if (comma >= 0) {
        val tail = tidy.substring(comma + 1).split(',', ' ').filter { it.isNotEmpty() }
        return if (tail.isNotEmpty() && tail.all { bare(it) in SUFFIXES }) {
            "${authorSort(tidy.substring(0, comma))}, ${tail.joinToString(" ")}"
        } else {
            tidy
        }
    }
    val organisation =
        words.firstOrNull()?.let { bare(it) == "the" } == true ||
            words.any { bare(it).let { w -> w in ORGANISATION || w == "&" || w == "and" } } ||
            tidy.any { it.isDigit() || it in ";/()" }
    if (organisation) return tidy
    var end = words.size
    while (end > 1 && bare(words[end - 1]) in SUFFIXES) end--
    val names = words.subList(0, end)
    val suffixes = words.subList(end, words.size)
    if (names.size < 2) return tidy
    var start = names.size - 1
    if (names.size > 2 && bare(names[start]) in KINSHIP) start--
    // Back over particles to the first capitalised one; the first word is always a given name.
    var at = start
    while (at > 1 && bare(names[at - 1]) in PARTICLES) {
        at--
        if (names[at].first().isUpperCase()) start = at
    }
    val out = names.subList(start, names.size).joinToString(" ") + ", " + names.subList(0, start).joinToString(" ")
    return if (suffixes.isEmpty()) out else out + ", " + suffixes.joinToString(" ")
}
