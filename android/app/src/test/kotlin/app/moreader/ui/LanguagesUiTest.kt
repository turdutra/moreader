package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import app.moreader.data.lang.DictionaryAnswer
import app.moreader.data.lang.DictionaryEntry
import app.moreader.data.lang.DictionaryState
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LookupKind
import app.moreader.data.lang.LookupState
import app.moreader.data.lang.PackDownload
import app.moreader.data.lang.Sense
import app.moreader.data.lang.Translation
import app.moreader.data.lang.TranslationState
import app.moreader.data.lang.WordEntries
import app.moreader.ui.lang.DictionaryRow
import app.moreader.ui.lang.LanguagesActions
import app.moreader.ui.lang.LanguagesScreen
import app.moreader.ui.lang.LanguagesState
import app.moreader.ui.lang.LanguagesTags
import app.moreader.ui.lang.LookupContent
import app.moreader.ui.lang.LookupTags
import app.moreader.ui.lang.ModelRow
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class LanguagesUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @Test fun `dictionaries and models are downloaded and deleted from their rows`() {
        val calls = mutableListOf<String>()
        rule.setContent {
            MoreaderTheme {
                LanguagesScreen(
                    LanguagesState(
                        loading = false,
                        dictionaries = listOf(DictionaryRow("en", 2_000_000, null, null), DictionaryRow("de", null, 1_000, null)),
                        models = listOf(ModelRow("pt", downloaded = false, download = null)),
                        target = "pt",
                        targets = listOf("pt", "es"),
                    ),
                    LanguagesActions(
                        onBack = {},
                        onRetry = {},
                        onTarget = { calls += "target $it" },
                        onDownloadDictionary = { calls += "get $it" },
                        onDeleteDictionary = { calls += "drop $it" },
                        onDownloadModel = { calls += "model $it" },
                        onDeleteModel = { calls += "unmodel $it" },
                    ),
                )
            }
        }
        rule.onNodeWithText("Look up words").assertIsDisplayed()
        rule.onNodeWithText("A dictionary: explains what a word means", substring = true).assertIsDisplayed()
        rule.onNodeWithText("Delete").performClick() // the installed German dictionary
        rule.onNode(hasScrollToNodeAction()).performScrollToNode(hasTestTag(LanguagesTags.TARGET))
        rule.onNodeWithText("Translate sentences").assertExists()
        rule.onNodeWithTag(LanguagesTags.TARGET).performClick()
        rule.onNodeWithText("Spanish").performClick()
        rule.onNode(hasScrollToNodeAction()).performScrollToNode(hasTestTag(LanguagesTags.model("pt")))
        rule.onNode(hasText("Download") and hasAnyAncestor(hasTestTag(LanguagesTags.model("pt")))).performClick()
        assertEquals(listOf("drop de", "target es", "model pt"), calls)
    }

    @Test fun `look up shows the expression's entry`() {
        val entry = DictionaryEntry("kick the bucket", "verb", listOf(Sense(listOf("To die."), emptyList())), listOf("bater as botas"))
        val word = DictionaryEntry("bucket", "noun", listOf(Sense(listOf("A container."), emptyList())), emptyList())
        rule.setContent {
            MoreaderTheme {
                LookupContent(
                    LookupState(
                        text = "kicked the bucket",
                        source = "en",
                        target = "pt",
                        dictionary =
                            DictionaryState.Found(
                                DictionaryAnswer(listOf(entry), listOf(WordEntries("bucket", listOf(word))), "Wiktionary, CC BY-SA"),
                            ),
                    ),
                )
            }
        }
        rule.onNodeWithText("kick the bucket  ·  verb").assertIsDisplayed()
        rule.onNodeWithText("bater as botas").assertIsDisplayed()
        rule.onNodeWithText("Wiktionary, CC BY-SA").assertIsDisplayed()
        // The words are not listed when the expression has an entry of its own.
        rule.onNodeWithText("A container.", substring = true).assertDoesNotExist()
        rule.onNodeWithTag(LookupTags.TRANSLATION).assertDoesNotExist()
    }

    @Test fun `what is missing is downloaded from the panel`() {
        var state by mutableStateOf(
            LookupState(LookupKind.Dictionary, source = "de", dictionary = DictionaryState.NoDictionary("de", onServer = true)),
        )
        var downloads by mutableStateOf(emptyMap<LanguagePack, PackDownload>())
        val asked = mutableListOf<LanguagePack>()
        rule.setContent { MoreaderTheme { LookupContent(state, downloads, { asked += it }) } }
        rule.onNodeWithText("No German dictionary on this phone.").assertIsDisplayed()
        rule.onNodeWithTag(LookupTags.DOWNLOAD).performClick()
        val dictionary = LanguagePack(LanguagePack.Kind.Dictionary, "de")
        assertEquals(listOf(dictionary), asked)

        rule.runOnIdle { downloads = mapOf(dictionary to PackDownload(0.5f)) }
        rule.onNodeWithTag(LookupTags.PROGRESS).assertIsDisplayed()
        rule.onNodeWithTag(LookupTags.DOWNLOAD).assertDoesNotExist()
        rule.runOnIdle { downloads = mapOf(dictionary to PackDownload(waitingForWifi = true)) }
        rule.onNodeWithText("Wi-Fi only", substring = true).assertIsDisplayed()

        rule.runOnIdle {
            state =
                LookupState(
                    LookupKind.Translation,
                    source = "de",
                    target = "pt",
                    translation = TranslationState.Result(Translation.ModelMissing(listOf("de", "pt"))),
                )
        }
        asked.clear()
        rule.onNodeWithTag(LookupTags.DOWNLOAD).performClick()
        assertEquals(listOf("de", "pt").map { LanguagePack(LanguagePack.Kind.Model, it) }, asked)

        // Nothing to download where the server has no dictionary of the language.
        rule.runOnIdle {
            state = LookupState(LookupKind.Dictionary, dictionary = DictionaryState.NoDictionary("de", onServer = false))
        }
        rule.onNodeWithText("on this server", substring = true).assertIsDisplayed()
        rule.onNodeWithTag(LookupTags.DOWNLOAD).assertDoesNotExist()
    }

    private fun said(text: String) = SemanticsMatcher.expectValue(SemanticsProperties.ContentDescription, listOf(text))

    @Test fun `TalkBack hears loading, the result and a failure from a container that stays`() {
        var state by mutableStateOf(LookupState(LookupKind.Translation, source = "de", target = "pt"))
        rule.setContent { MoreaderTheme { LookupContent(state) } }
        val panel = rule.onNodeWithTag(LookupTags.ROOT)
        panel.assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        panel.assert(said("Loading…"))
        rule.runOnIdle { state = state.copy(translation = TranslationState.Result(Translation.Done("cão"))) }
        panel.assert(said("cão"))
        rule.runOnIdle { state = state.copy(translation = TranslationState.Result(Translation.Failed)) }
        panel.assert(said("The translation failed."))
    }

    @Config(qualifiers = "w800dp-h360dp-land")
    @Test
    fun `lying down the Download button is beside the text`() {
        val state = LookupState(LookupKind.Dictionary, dictionary = DictionaryState.NoDictionary("de", onServer = true))
        rule.setContent { MoreaderTheme { LookupContent(state) } }
        val text = rule.onNodeWithText("No German dictionary on this phone.").getBoundsInRoot()
        val button = rule.onNodeWithTag(LookupTags.DOWNLOAD).getBoundsInRoot()
        assertTrue(button.left >= text.right)
    }
}
