package app.moreader.ui.phone

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.repo.PhoneCopies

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

/** A download arrow over [tray], what it lands on. */
private fun arrow(
    name: String,
    tray: PathBuilder.() -> Unit,
): ImageVector =
    ImageVector
        .Builder(name, 24.dp, 24.dp, 24f, 24f)
        .path(fill = SolidColor(Color.Black)) {
            moveTo(9.5f, 2f)
            horizontalLineTo(14.5f)
            verticalLineTo(9f)
            horizontalLineTo(19f)
            lineTo(12f, 16.5f)
            lineTo(5f, 9f)
            horizontalLineTo(9.5f)
            close()
            tray()
        }.build()

private fun PathBuilder.bar(
    from: Float,
    to: Float,
) {
    moveTo(from, 19f)
    horizontalLineTo(to)
    verticalLineTo(22f)
    horizontalLineTo(from)
    close()
}

private val DownloadedIcon = arrow("Downloaded") { bar(4f, 20f) }

/** The line in pieces, so that the two differ in more than colour. */
private val TemporaryIcon =
    arrow("Temporary") {
        bar(4f, 7.5f)
        bar(10.25f, 13.75f)
        bar(16.5f, 20f)
    }

// The same in light and dark: they lie on covers.
private val Green = Color(0xFF2E7D32)
private val Yellow = Color(0xFFFFCA28)

/** What is on this phone, for the marks on the covers. */
val LocalPhoneCopies = compositionLocalOf { PhoneCopies() }

object PhoneBadgeTags {
    const val BADGE = "phone-badge"
    const val DOWNLOADED = "downloaded-badge"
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

/**
 * On the cover of a server book that is on this phone: a green arrow when it is downloaded, a yellow one when it is a
 * temporary copy (it was only opened). Nothing on a book that is not here.
 */
@Composable
fun CopyBadge(
    workId: Long,
    modifier: Modifier = Modifier,
) {
    val copies = LocalPhoneCopies.current
    when (workId) {
        in copies.downloaded -> {
            CoverBadge(
                DownloadedIcon,
                stringResource(R.string.download_action_done),
                Green,
                Color.White,
                modifier.testTag(PhoneBadgeTags.DOWNLOADED),
            )
        }

        in copies.temporary -> {
            CoverBadge(
                TemporaryIcon,
                stringResource(R.string.phone_temporary),
                Yellow,
                Color.Black,
                modifier.testTag(PhoneBadgeTags.TEMPORARY),
            )
        }
    }
}

@Composable
private fun CoverBadge(
    icon: ImageVector,
    description: String,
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
