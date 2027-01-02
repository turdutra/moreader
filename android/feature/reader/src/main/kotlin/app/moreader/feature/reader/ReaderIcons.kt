package app.moreader.feature.reader

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/** The few icons the reader needs that material-icons-core does not have (Material outlines, 24 x 24). */
internal object ReaderIcons {
    private fun icon(
        name: String,
        draw: PathBuilder.() -> Unit,
    ): ImageVector =
        ImageVector
            .Builder(name, 24.dp, 24.dp, 24f, 24f)
            .apply { path(fill = SolidColor(Color.Black), pathBuilder = draw) }
            .build()

    /** Scissors: clippings. */
    val Clip: ImageVector by lazy {
        ImageVector
            .Builder("Clip", 24.dp, 24.dp, 24f, 24f)
            .addPath(
                addPathNodes(
                    "M9.64,7.64c0.23,-0.5 0.36,-1.05 0.36,-1.64 0,-2.21 -1.79,-4 -4,-4S2,3.79 2,6s1.79,4 4,4c0.59,0 1.14,-0.13 " +
                        "1.64,-0.36L10,12l-2.36,2.36C7.14,14.13 6.59,14 6,14c-2.21,0 -4,1.79 -4,4s1.79,4 4,4 4,-1.79 4,-4c0,-0.59 " +
                        "-0.13,-1.14 -0.36,-1.64L12,14l7,7h3v-1L9.64,7.64zM6,8c-1.1,0 -2,-0.89 -2,-2s0.9,-2 2,-2 2,0.89 2,2 " +
                        "-0.9,2 -2,2zM6,20c-1.1,0 -2,-0.89 -2,-2s0.9,-2 2,-2 2,0.89 2,2 -0.9,2 -2,2zM12,12.5c-0.28,0 -0.5,-0.22 " +
                        "-0.5,-0.5s0.22,-0.5 0.5,-0.5 0.5,0.22 0.5,0.5 -0.22,0.5 -0.5,0.5zM19,3l-6,6 2,2 7,-7V3h-3z",
                ),
                fill = SolidColor(Color.Black),
            ).build()
    }

    val Bookmark: ImageVector by lazy {
        icon("Bookmark") {
            moveTo(6f, 3f)
            lineTo(18f, 3f)
            lineTo(18f, 21f)
            lineTo(12f, 17f)
            lineTo(6f, 21f)
            close()
        }
    }

    val BookmarkOutline: ImageVector by lazy {
        icon("BookmarkOutline") {
            moveTo(6f, 3f)
            lineTo(18f, 3f)
            lineTo(18f, 21f)
            lineTo(12f, 17f)
            lineTo(6f, 21f)
            close()
            // The hole (wound the other way, so it is cut out).
            moveTo(8f, 5f)
            lineTo(8f, 17.2f)
            lineTo(12f, 14.6f)
            lineTo(16f, 17.2f)
            lineTo(16f, 5f)
            close()
        }
    }

    /** A speaker with sound waves: read aloud. */
    val Speak: ImageVector by lazy {
        icon("Speak") {
            moveTo(3f, 9f)
            lineTo(7f, 9f)
            lineTo(12f, 4f)
            lineTo(12f, 20f)
            lineTo(7f, 15f)
            lineTo(3f, 15f)
            close()
            moveTo(14f, 7.5f)
            curveTo(17.5f, 9f, 17.5f, 15f, 14f, 16.5f)
            lineTo(14f, 14.3f)
            curveTo(15.3f, 13.3f, 15.3f, 10.7f, 14f, 9.7f)
            close()
            moveTo(14f, 3.2f)
            curveTo(23f, 5f, 23f, 19f, 14f, 20.8f)
            lineTo(14f, 18.7f)
            curveTo(20f, 17f, 20f, 7f, 14f, 5.3f)
            close()
        }
    }

    /** Headphones: listen to the audiobook. */
    val Listen: ImageVector by lazy {
        icon("Listen") {
            moveTo(12f, 3f)
            curveTo(7f, 3f, 3f, 7f, 3f, 12f)
            lineTo(3f, 19f)
            curveTo(3f, 20.1f, 3.9f, 21f, 5f, 21f)
            lineTo(9f, 21f)
            lineTo(9f, 13f)
            lineTo(5f, 13f)
            lineTo(5f, 12f)
            curveTo(5f, 8.1f, 8.1f, 5f, 12f, 5f)
            curveTo(15.9f, 5f, 19f, 8.1f, 19f, 12f)
            lineTo(19f, 13f)
            lineTo(15f, 13f)
            lineTo(15f, 21f)
            lineTo(19f, 21f)
            curveTo(20.1f, 21f, 21f, 20.1f, 21f, 19f)
            lineTo(21f, 12f)
            curveTo(21f, 7f, 17f, 3f, 12f, 3f)
            close()
        }
    }

    val Pause: ImageVector by lazy {
        icon("Pause") {
            moveTo(6f, 5f)
            lineTo(10f, 5f)
            lineTo(10f, 19f)
            lineTo(6f, 19f)
            close()
            moveTo(14f, 5f)
            lineTo(18f, 5f)
            lineTo(18f, 19f)
            lineTo(14f, 19f)
            close()
        }
    }

    val Previous: ImageVector by lazy {
        icon("Previous") {
            moveTo(6f, 6f)
            lineTo(8f, 6f)
            lineTo(8f, 18f)
            lineTo(6f, 18f)
            close()
            moveTo(9.5f, 12f)
            lineTo(18f, 6f)
            lineTo(18f, 18f)
            close()
        }
    }

    val Next: ImageVector by lazy {
        icon("Next") {
            moveTo(16f, 6f)
            lineTo(18f, 6f)
            lineTo(18f, 18f)
            lineTo(16f, 18f)
            close()
            moveTo(14.5f, 12f)
            lineTo(6f, 18f)
            lineTo(6f, 6f)
            close()
        }
    }
}
