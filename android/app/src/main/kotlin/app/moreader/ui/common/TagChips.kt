package app.moreader.ui.common

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R

object TagChipTags {
    const val ROW = "tag-chips"
    const val MORE = "tag-chips-more"

    fun genre(slug: String) = "tag-chips-genre-$slug"
}

/** More than this many are folded behind "+7". */
private const val SHOWN = 8

/**
 * What a book or a series is about: its genres, then its tags, in one row that looks the same everywhere. A tap on a
 * genre filters the Library by it (ADR 0026).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TagChips(
    genres: List<String>,
    tags: List<String>,
    onGenre: ((String) -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val named = genres.distinct().map { it to genreName(it) }
    val names = named.map { it.second.lowercase() }.toSet()
    // A tag that only repeats a genre says nothing new.
    val others = tags.distinct().filterNot { it.lowercase() in names }
    val total = named.size + others.size
    if (total == 0) return
    var all by rememberSaveable(genres, tags) { mutableStateOf(false) }
    val shown = if (all || total <= SHOWN + 1) total else SHOWN
    FlowRow(
        modifier.testTag(TagChipTags.ROW),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        named.take(shown).forEach { (slug, name) ->
            SmallChip(name, Modifier.testTag(TagChipTags.genre(slug)), onClick = onGenre?.let { { it(slug) } })
        }
        others.take((shown - named.size).coerceAtLeast(0)).forEach { SmallChip(it) }
        if (shown < total) {
            SmallChip(
                stringResource(R.string.tags_more, total - shown),
                Modifier.testTag(TagChipTags.MORE),
                onClick = { all = true },
            )
        }
    }
}

/** A small label: a tag, or a state of the book ("Hidden"). */
@Composable
fun SmallChip(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surfaceContainerHighest,
    onClick: (() -> Unit)? = null,
) {
    val shape = RoundedCornerShape(12.dp)
    Surface(
        color = color,
        shape = shape,
        modifier = if (onClick == null) modifier else modifier.clip(shape).clickable(onClick = onClick),
    ) {
        Text(text, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp))
    }
}
