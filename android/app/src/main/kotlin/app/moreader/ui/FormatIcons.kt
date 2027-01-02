package app.moreader.ui

import androidx.compose.material.icons.materialIcon
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path

/** The two ways to take in a book; the core icons have neither. Drawn as the website's. */
object FormatIcons {
    val Headphones: ImageVector by lazy {
        materialIcon("Format.Headphones") {
            line {
                moveTo(4f, 15f)
                verticalLineToRelative(-3f)
                arcToRelative(8f, 8f, 0f, false, true, 16f, 0f)
                verticalLineToRelative(3f)
            }
            line { cup(3f) }
            line { cup(16.5f) }
        }
    }

    val Book: ImageVector by lazy {
        materialIcon("Format.Book") {
            line {
                moveTo(12f, 6.5f)
                curveTo(10f, 4.8f, 7f, 4.5f, 3.5f, 4.8f)
                verticalLineToRelative(13.4f)
                curveTo(7f, 17.9f, 10f, 18.3f, 12f, 20f)
                curveToRelative(2f, -1.7f, 5f, -2.1f, 8.5f, -1.8f)
                verticalLineTo(4.8f)
                curveTo(17f, 4.5f, 14f, 4.8f, 12f, 6.5f)
                close()
                moveTo(12f, 6.5f)
                verticalLineTo(20f)
            }
        }
    }

    private fun PathBuilder.cup(x: Float) {
        moveTo(x, 14f)
        horizontalLineToRelative(4.5f)
        verticalLineToRelative(6.5f)
        horizontalLineToRelative(-4.5f)
        close()
    }

    private fun ImageVector.Builder.line(draw: PathBuilder.() -> Unit) =
        path(
            stroke = SolidColor(Color.Black),
            strokeLineWidth = 2f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
            pathBuilder = draw,
        )
}
