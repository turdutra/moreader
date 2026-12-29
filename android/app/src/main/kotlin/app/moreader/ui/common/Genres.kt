package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import app.moreader.R

private val GENRES =
    mapOf(
        "fantasy" to R.string.genre_fantasy,
        "science-fiction" to R.string.genre_science_fiction,
        "dystopian" to R.string.genre_dystopian,
        "horror" to R.string.genre_horror,
        "mystery" to R.string.genre_mystery,
        "thriller" to R.string.genre_thriller,
        "crime" to R.string.genre_crime,
        "romance" to R.string.genre_romance,
        "historical-fiction" to R.string.genre_historical_fiction,
        "literary-fiction" to R.string.genre_literary_fiction,
        "classics" to R.string.genre_classics,
        "adventure" to R.string.genre_adventure,
        "war" to R.string.genre_war,
        "western" to R.string.genre_western,
        "humor" to R.string.genre_humor,
        "short-stories" to R.string.genre_short_stories,
        "poetry" to R.string.genre_poetry,
        "drama" to R.string.genre_drama,
        "mythology" to R.string.genre_mythology,
        "young-adult" to R.string.genre_young_adult,
        "children" to R.string.genre_children,
        "comics" to R.string.genre_comics,
        "biography" to R.string.genre_biography,
        "history" to R.string.genre_history,
        "true-crime" to R.string.genre_true_crime,
        "politics" to R.string.genre_politics,
        "society" to R.string.genre_society,
        "philosophy" to R.string.genre_philosophy,
        "psychology" to R.string.genre_psychology,
        "religion" to R.string.genre_religion,
        "science" to R.string.genre_science,
        "mathematics" to R.string.genre_mathematics,
        "technology" to R.string.genre_technology,
        "business" to R.string.genre_business,
        "self-help" to R.string.genre_self_help,
        "health" to R.string.genre_health,
        "art" to R.string.genre_art,
        "music" to R.string.genre_music,
        "travel" to R.string.genre_travel,
        "cooking" to R.string.genre_cooking,
        "nature" to R.string.genre_nature,
        "sports" to R.string.genre_sports,
        "essays" to R.string.genre_essays,
        "education" to R.string.genre_education,
    )

/** The fixed list of genres (ADR 0026), as the editor of a book offers them. */
val GENRE_SLUGS: List<String> get() = GENRES.keys.toList()

/** A genre slug in words (ADR 0026); one the app does not know shows as it is. */
@Composable
fun genreName(slug: String): String = GENRES[slug]?.let { stringResource(it) } ?: slug
