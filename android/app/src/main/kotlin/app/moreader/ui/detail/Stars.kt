package app.moreader.ui.detail

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.ui.common.ratingText
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** Five hollow stars to rate with: the left half of a star is the half, the right half the whole one. */
@Composable
internal fun StarRating(
    halfStars: Int?,
    onPick: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val spoken =
        if (halfStars == null) {
            stringResource(R.string.detail_not_rated)
        } else {
            stringResource(R.string.detail_rating_description, ratingText(halfStars))
        }
    val color = MaterialTheme.colorScheme.primary
    Row(modifier.testTag(PersonalTags.RATING).semantics { contentDescription = spoken }) {
        for (star in 0 until 5) {
            val filled = ((halfStars ?: 0) - 2 * star).coerceIn(0, 2)
            Box(Modifier.size(width = 34.dp, height = 40.dp)) {
                Canvas(Modifier.fillMaxSize()) {
                    val path = starPath(size.width / 2, size.height / 2, size.width * 0.46f)
                    if (filled > 0) clipRect(right = size.width * filled / 2f) { drawPath(path, color) }
                    drawPath(path, color, style = Stroke(width = 1.5.dp.toPx()))
                }
                Row(Modifier.fillMaxSize()) {
                    for (half in 1..2) {
                        val value = 2 * star + half
                        val label = stringResource(R.string.detail_rate_stars, ratingText(value))
                        Box(
                            Modifier
                                .width(17.dp)
                                .fillMaxHeight()
                                .testTag(PersonalTags.rating(value))
                                .semantics { contentDescription = label }
                                .clickable(role = Role.Button) { onPick(value) },
                        )
                    }
                }
            }
        }
    }
}

/** A five-pointed star with its tip up. */
private fun starPath(
    x: Float,
    y: Float,
    radius: Float,
): Path =
    Path().apply {
        for (i in 0 until 10) {
            val r = if (i % 2 == 0) radius else radius * 0.45f
            val angle = -PI / 2 + i * PI / 5
            val px = x + (r * cos(angle)).toFloat()
            val py = y + (r * sin(angle)).toFloat()
            if (i == 0) moveTo(px, py) else lineTo(px, py)
        }
        close()
    }
