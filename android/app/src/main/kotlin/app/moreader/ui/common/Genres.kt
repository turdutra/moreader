package app.moreader.ui.common

import androidx.compose.runtime.Composable

/** A genre slug in words (ADR 0026). One the app has no name for shows as the slug's own words. */
@Composable
fun genreName(slug: String): String = slug.replace('-', ' ').replaceFirstChar { it.titlecase() }
