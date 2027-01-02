package app.moreader

import app.moreader.ahead.ContinueAhead
import app.moreader.ahead.NextVolumeAhead
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.FinishedDownloads
import app.moreader.data.download.LocalDownloads
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.fonts.FontRepository
import app.moreader.data.instep.InStepPort
import app.moreader.data.instep.VoiceSource
import app.moreader.data.journal.ClippingRepository
import app.moreader.data.journal.JournalRepository
import app.moreader.data.library.LibraryFilters
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneLinker
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.RecentFiles
import app.moreader.data.repo.SimilarBook
import app.moreader.data.repo.SimilarRepository
import app.moreader.data.sync.AnnotationRepository
import app.moreader.data.sync.BookmarkRepository
import app.moreader.data.sync.FolderRepository
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.LostChanges
import app.moreader.data.sync.ProgressStore
import app.moreader.data.sync.ShelfRepository
import app.moreader.data.sync.SyncRepository
import app.moreader.data.sync.SyncWriter
import app.moreader.data.words.WordRepository

/**
 * Everything that belongs to one login and works offline (ADR 0015): the stores over Room that the screens read and
 * write, the downloads, and the sync. Built once per login by the [AppContainer]; a new login gets a new one.
 */
class AccountServices(
    val session: ActiveSession,
    val api: MoreaderApi,
    val db: MoreaderDatabase,
    val writer: SyncWriter,
    val progress: ProgressStore,
    val shelf: ShelfRepository,
    val hidden: HiddenRepository,
    val folders: FolderRepository,
    val bookmarks: BookmarkRepository,
    val downloads: DownloadManager,
    /** "After finishing a book": what to ask or remove when a downloaded book is finished. */
    val finished: FinishedDownloads,
    val sync: SyncRepository,
    val mappers: Mappers,
    /** Highlights and bookmarks of ebooks and audiobooks (ADR 0020). */
    val annotations: AnnotationRepository,
    val exporter: AnnotationExporter,
    /** The libraries the user chose not to see. */
    val libraries: LibraryVisibilityRepository,
    /** The Journal: the timeline, the statistics and the reading goal (ADR 0023). */
    val journal: JournalRepository,
    /** Quotes, pages, regions and moments the user kept. */
    val clippings: ClippingRepository,
    /** The words that were looked up, and the account's own fonts (ADR 0039). */
    val words: WordRepository,
    val fonts: FontRepository,
    /** What the readers and the player open from the device: [downloads] and the books from the phone. */
    val local: LocalDownloads = downloads,
    /** Links books from the phone to this server's copy (ADR 0024); null in tests that need none. */
    val phoneLinker: PhoneLinker? = null,
    val phoneBooks: PhoneBooks? = null,
    /** What is on this phone, for the Library (ADR 0024); null in tests that need none. */
    val localBooks: LocalBooks? = null,
    /** Language, appearance, translation language and dictionaries, the same on every device (ADR 0025). */
    val settings: AccountSettingsRepository,
    /** The Library's default filter and what it offers; null in tests that need none. */
    val filters: LibraryFilters? = null,
    /** What the page of a book learned about its files, for the reader it leads to. */
    val recentFiles: RecentFiles = RecentFiles(),
    /** The other format's place (ADR 0040); null in tests that need none. */
    val inStep: InStepPort? = null,
    /** "Listen" in the ebook reader (ADR 0040, level 2); null in tests that need none. */
    val voice: VoiceSource? = null,
    /** Makes the books that are read at the moment ready (ADR 0035); null in tests that need none. */
    val ahead: ContinueAhead? = null,
    /** Makes the next volume of a comic ready near the end of one (ADR 0039 slice 8); null in tests that need none. */
    val nextVolume: NextVolumeAhead? = null,
    /** What a server restored from an older copy does not have (ADR 0038); null in tests that need none. */
    val lost: LostChanges? = null,
) {
    /**
     * The rows of suggestions already shown (ADR 0027), by book (0: "For you") or series: a page that is opened again with Back
     * has its row in the first frame, so its scroll position holds. Used on the main thread only.
     */
    val similarShown =
        object : LinkedHashMap<String, List<SimilarBook>>() {
            override fun removeEldestEntry(eldest: Map.Entry<String, List<SimilarBook>>) = size > SimilarRepository.KEPT_BOOKS
        }
}
