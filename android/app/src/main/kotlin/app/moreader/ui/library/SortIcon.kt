package app.moreader.ui.library

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/** Three lines of falling length, the usual sign for sorting. */
internal val SortIcon: ImageVector by lazy {
    ImageVector
        .Builder(name = "Sort", defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .apply {
            path(fill = SolidColor(Color.Black)) {
                moveTo(3f, 6f)
                horizontalLineTo(21f)
                verticalLineTo(8f)
                horizontalLineTo(3f)
                close()
                moveTo(3f, 11f)
                horizontalLineTo(15f)
                verticalLineTo(13f)
                horizontalLineTo(3f)
                close()
                moveTo(3f, 16f)
                horizontalLineTo(9f)
                verticalLineTo(18f)
                horizontalLineTo(3f)
                close()
            }
        }.build()
}
