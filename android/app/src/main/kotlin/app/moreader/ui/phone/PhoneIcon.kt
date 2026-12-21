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

object PhoneBadgeTags {
    const val BADGE = "phone-badge"
}

/** The small badge on the cover of a book that is only on this phone. */
@Composable
fun PhoneBadge(modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.testTag(PhoneBadgeTags.BADGE),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
    ) {
        Box(Modifier.padding(4.dp)) {
            Icon(PhoneIcon, contentDescription = stringResource(R.string.phone_chip), modifier = Modifier.size(14.dp))
        }
    }
}
