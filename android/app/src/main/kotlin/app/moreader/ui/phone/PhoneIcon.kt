package app.moreader.ui.phone

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R

/** A phone, outlined (the icon set the app links has none). */
val PhoneIcon: ImageVector =
    ImageVector
        .Builder("Phone", 24.dp, 24.dp, 24f, 24f)
        .path(fill = SolidColor(Color.Black), pathFillType = PathFillType.EvenOdd) {
            // The body, a rounded rectangle with the screen cut out of it.
            moveTo(8f, 1f)
            horizontalLineTo(16f)
            arcTo(2f, 2f, 0f, false, true, 18f, 3f)
            verticalLineTo(21f)
            arcTo(2f, 2f, 0f, false, true, 16f, 23f)
            horizontalLineTo(8f)
            arcTo(2f, 2f, 0f, false, true, 6f, 21f)
            verticalLineTo(3f)
            arcTo(2f, 2f, 0f, false, true, 8f, 1f)
            close()
            moveTo(8f, 4f)
            verticalLineTo(18f)
            horizontalLineTo(16f)
            verticalLineTo(4f)
            close()
        }.build()

/** A clock, outlined: a copy that is here for now. */
private val ClockIcon: ImageVector =
    ImageVector
        .Builder("Clock", 24.dp, 24.dp, 24f, 24f)
        .path(fill = SolidColor(Color.Black), pathFillType = PathFillType.EvenOdd) {
            moveTo(12f, 2f)
            arcTo(10f, 10f, 0f, true, true, 12f, 22f)
            arcTo(10f, 10f, 0f, true, true, 12f, 2f)
            close()
            moveTo(12f, 4f)
            arcTo(8f, 8f, 0f, true, true, 12f, 20f)
            arcTo(8f, 8f, 0f, true, true, 12f, 4f)
            close()
            // The hands.
            moveTo(11f, 7f)
            horizontalLineTo(12.5f)
            verticalLineTo(12.2f)
            lineTo(17f, 14.9f)
            lineTo(16.2f, 16.1f)
            lineTo(11f, 13f)
            close()
        }.build()

object PhoneBadgeTags {
    const val BADGE = "phone-badge"
    const val TEMPORARY = "temporary-badge"
}

/** The small badge on the cover of a book that is only on this phone. */
@Composable
fun PhoneBadge(modifier: Modifier = Modifier) =
    CoverBadge(
        PhoneIcon,
        stringResource(R.string.phone_chip),
        MaterialTheme.colorScheme.primaryContainer,
        MaterialTheme.colorScheme.onPrimaryContainer,
        modifier.testTag(PhoneBadgeTags.BADGE),
    )

/** On the cover of a book that is here only because it was opened: the card says "Temporary copy" in words. */
@Composable
fun TemporaryBadge(modifier: Modifier = Modifier) =
    CoverBadge(
        ClockIcon,
        null,
        MaterialTheme.colorScheme.tertiaryContainer,
        MaterialTheme.colorScheme.onTertiaryContainer,
        modifier.testTag(PhoneBadgeTags.TEMPORARY),
    )

@Composable
private fun CoverBadge(
    icon: ImageVector,
    description: String?,
    color: Color,
    contentColor: Color,
    modifier: Modifier,
) {
    Surface(modifier = modifier, shape = CircleShape, color = color, contentColor = contentColor) {
        Box(Modifier.padding(4.dp)) {
            Icon(icon, contentDescription = description, modifier = Modifier.size(14.dp))
        }
    }
}
