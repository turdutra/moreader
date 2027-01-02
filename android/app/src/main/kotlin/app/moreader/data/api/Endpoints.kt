package app.moreader.data.api

import kotlinx.serialization.descriptors.SerialDescriptor

/** One operation of openapi.json that the app calls. ApiContractTest checks it against the spec. */
data class Endpoint(
    val operationId: String,
    val method: String,
    /** The path template exactly as in openapi.json, e.g. `/api/v1/works/{id}`. */
    val path: String,
    /** Query parameters the app sends; each must be declared by the operation. */
    val query: Set<String> = emptySet(),
)

private val IMPORT_OPTIONS = setOf("reviews", "shelves", "to_read")

object Endpoints {
    val info = Endpoint("info", "GET", "/api/v1/info")
    val login = Endpoint("login", "POST", "/api/v1/auth/login")
    val logout = Endpoint("logout", "POST", "/api/v1/auth/logout")
    val me = Endpoint("me", "GET", "/api/v1/auth/me")
    val checkInvite = Endpoint("check_invite", "POST", "/api/v1/invite/check")
    val redeemInvite = Endpoint("redeem_invite", "POST", "/api/v1/invite/redeem")
    val listWorks = Endpoint("list_works", "GET", "/api/v1/works", setOf("limit", "offset", "q", "filter", "include_hidden", "sort"))
    val listLibrary =
        Endpoint("list_library", "GET", "/api/v1/library", setOf("limit", "offset", "q", "filter", "include_hidden", "sort"))
    val listLibraryIds = Endpoint("list_library_ids", "GET", "/api/v1/library/ids", setOf("q", "filter", "include_hidden", "sort"))
    val getFacets = Endpoint("get_facets", "GET", "/api/v1/facets", setOf("tag_q"))
    val updateWork = Endpoint("edit_work", "PATCH", "/api/v1/works/{id}")
    val getWork = Endpoint("get_work", "GET", "/api/v1/works/{id}")
    val similarToSeries = Endpoint("get_similar_to_series", "GET", "/api/v1/series/{id}/similar")
    val similarWorks = Endpoint("get_similar_books", "GET", "/api/v1/works/{id}/similar")
    val myRecommendations = Endpoint("get_recommendations", "GET", "/api/v1/me/recommendations")
    val getCover = Endpoint("get_cover", "GET", "/api/v1/works/{id}/cover", setOf("size"))
    val listContinue = Endpoint("list_continue", "GET", "/api/v1/continue", setOf("limit", "include_hidden"))

    val getItem = Endpoint("get_item", "GET", "/api/v1/items/{id}")
    val getItemByFingerprint = Endpoint("get_item_by_fingerprint", "GET", "/api/v1/items/by-fingerprint/{fingerprint}")
    val listItemChapters = Endpoint("list_item_chapters", "GET", "/api/v1/items/{id}/chapters")
    val inStep = Endpoint("in_step", "GET", "/api/v1/works/{id}/in-step", setOf("item"))
    val inStepSentences = Endpoint("in_step_sentences", "GET", "/api/v1/works/{id}/in-step/sentences", setOf("item", "chapter"))
    val listVoiceModels = Endpoint("list_voice_models", "GET", "/api/v1/voice-models")
    val installVoiceModel = Endpoint("install_voice_model", "POST", "/api/v1/voice-models/{language}")
    val removeVoiceModel = Endpoint("remove_voice_model", "DELETE", "/api/v1/voice-models/{language}")
    val getAlignment = Endpoint("alignment", "GET", "/api/v1/works/{id}/alignment")
    val startAlignment = Endpoint("start_alignment", "POST", "/api/v1/works/{id}/alignment")
    val acceptAlignment = Endpoint("accept_alignment", "POST", "/api/v1/works/{id}/alignment/accept")
    val removeAlignment = Endpoint("remove_alignment", "DELETE", "/api/v1/works/{id}/alignment")
    val listItemFiles = Endpoint("list_item_files", "GET", "/api/v1/items/{id}/files")
    val getFileContent = Endpoint("get_file_content", "GET", "/api/v1/files/{id}/content")
    val addListening = Endpoint("add_listening", "POST", "/api/v1/items/{id}/listening")
    val addReading = Endpoint("add_reading", "POST", "/api/v1/items/{id}/reading")
    val listItemPages = Endpoint("list_item_pages", "GET", "/api/v1/items/{id}/pages")
    val getItemPage = Endpoint("get_item_page", "GET", "/api/v1/items/{id}/pages/{index}", setOf("width"))
    val hideItemPage = Endpoint("hide_item_page", "POST", "/api/v1/items/{id}/pages/{index}/hide", setOf("dry_run"))
    val showItemPage = Endpoint("show_item_page", "POST", "/api/v1/items/{id}/pages/{index}/show")
    val getRepeatedPages = Endpoint("get_repeated_pages", "GET", "/api/v1/series/{id}/repeated-pages")
    val getProgress = Endpoint("get_progress", "GET", "/api/v1/items/{id}/progress")
    val putProgress = Endpoint("put_progress", "PUT", "/api/v1/items/{id}/progress")
    val listSeries = Endpoint("list_series", "GET", "/api/v1/series", setOf("limit", "offset", "q", "include_hidden", "sort"))
    val getSeries = Endpoint("get_series", "GET", "/api/v1/series/{id}", setOf("include_hidden"))
    val listDevices = Endpoint("list_devices", "GET", "/api/v1/auth/devices")

    // ---- phase 7: sync, the user's own data, folders, hiding and bookmarks ----
    val getMyChanges = Endpoint("get_my_changes", "GET", "/api/v1/me/changes", setOf("since"))
    val listProgress = Endpoint("list_progress", "GET", "/api/v1/progress", setOf("since"))
    val putMyReview = Endpoint("put_my_review", "PUT", "/api/v1/works/{id}/review")
    val deleteMyReview = Endpoint("delete_my_review", "DELETE", "/api/v1/works/{id}/review")
    val listWorkReads = Endpoint("list_work_reads", "GET", "/api/v1/works/{id}/reads")
    val createRead = Endpoint("create_read", "POST", "/api/v1/works/{id}/reads")
    val updateRead = Endpoint("update_read", "PATCH", "/api/v1/reads/{id}")
    val deleteRead = Endpoint("delete_read", "DELETE", "/api/v1/reads/{id}")
    val listCollections = Endpoint("list_collections", "GET", "/api/v1/collections")
    val createCollection = Endpoint("create_collection", "POST", "/api/v1/collections")
    val updateCollection = Endpoint("update_collection", "PATCH", "/api/v1/collections/{id}")
    val deleteCollection = Endpoint("delete_collection", "DELETE", "/api/v1/collections/{id}")
    val moveCollection = Endpoint("move_collection", "POST", "/api/v1/collections/{id}/move")
    val setCollectionOrder = Endpoint("set_collection_order", "PUT", "/api/v1/collections/{id}/order")
    val addCollectionWorks = Endpoint("add_collection_works", "POST", "/api/v1/collections/{id}/works")
    val removeCollectionWork = Endpoint("remove_collection_work", "DELETE", "/api/v1/collections/{id}/works/{work_id}")
    val listCollectionWorks =
        Endpoint("list_collection_works", "GET", "/api/v1/collections/{id}/works", setOf("limit", "offset", "include_hidden"))
    val hideWorks = Endpoint("hide_works", "POST", "/api/v1/me/hidden")
    val showWorks = Endpoint("unhide_works", "POST", "/api/v1/me/hidden/remove")
    val listWorkIds = Endpoint("list_work_ids", "GET", "/api/v1/works/ids", setOf("q", "filter", "include_hidden", "sort"))
    val listSeriesIds = Endpoint("list_series_ids", "GET", "/api/v1/series/ids", setOf("q", "filter", "include_hidden", "sort"))
    val listSeriesWorks = Endpoint("list_series_work_ids", "POST", "/api/v1/series/works")
    val unhideWork = Endpoint("unhide_work", "DELETE", "/api/v1/me/hidden/{work_id}")
    val librarySummaries = Endpoint("list_library_summaries", "GET", "/api/v1/libraries/summary")
    val getMySettings = Endpoint("get_my_settings", "GET", "/api/v1/me/settings")
    val updateMySettings = Endpoint("update_my_settings", "PATCH", "/api/v1/me/settings")
    val getMyLibraries = Endpoint("get_my_libraries", "GET", "/api/v1/me/libraries")
    val setMyLibraries = Endpoint("set_my_libraries", "PUT", "/api/v1/me/libraries")
    val createItemBookmark = Endpoint("create_item_bookmark", "POST", "/api/v1/items/{id}/bookmarks")
    val updateBookmark = Endpoint("update_bookmark", "PATCH", "/api/v1/bookmarks/{id}")
    val deleteBookmark = Endpoint("delete_bookmark", "DELETE", "/api/v1/bookmarks/{id}")

    // ---- reader 2 (ADR 0020): highlights and bookmarks, the Markdown export and the dictionaries ----
    val createAnnotation = Endpoint("create_item_annotation", "POST", "/api/v1/items/{id}/annotations")
    val updateAnnotation = Endpoint("update_annotation", "PATCH", "/api/v1/annotations/{id}")
    val deleteAnnotation = Endpoint("delete_annotation", "DELETE", "/api/v1/annotations/{id}")
    val exportAnnotations = Endpoint("export_work_annotations", "GET", "/api/v1/works/{id}/annotations/export.md")
    val listDictionaries = Endpoint("list_dictionaries", "GET", "/api/v1/dictionaries")
    val getDictionaryFile = Endpoint("download_dictionary", "GET", "/api/v1/dictionaries/{lang}/file")

    // ---- identify (ADR 0022) ----
    val getWorkMatch = Endpoint("get_work_match", "GET", "/api/v1/works/{id}/match")
    val searchCandidates = Endpoint("search_candidates", "GET", "/api/v1/works/{id}/candidates", setOf("q", "author", "isbn"))
    val applyCandidate = Endpoint("apply_candidate", "POST", "/api/v1/works/{id}/apply")
    val markNoMatch = Endpoint("mark_no_match", "POST", "/api/v1/works/{id}/no-match")
    val getCandidateCover =
        Endpoint("get_candidate_cover", "GET", "/api/v1/candidates/cover", setOf("work_id", "provider", "external_id"))

    // ---- the Journal and clippings (ADR 0023) ----
    val createClipping = Endpoint("create_clipping", "POST", "/api/v1/items/{id}/clippings")
    val updateClipping = Endpoint("update_clipping", "PATCH", "/api/v1/clippings/{id}")
    val deleteClipping = Endpoint("delete_clipping", "DELETE", "/api/v1/clippings/{id}")
    val listMyClippings = Endpoint("list_my_clippings", "GET", "/api/v1/me/clippings", setOf("limit", "offset"))
    val getMyJournal = Endpoint("get_my_journal", "GET", "/api/v1/me/journal", setOf("limit", "offset"))
    val getJournalSummary =
        Endpoint("get_my_journal_summary", "GET", "/api/v1/me/journal/summary", setOf("year", "tz_offset_minutes"))
    val getMyStats = Endpoint("get_my_stats", "GET", "/api/v1/me/stats", setOf("year", "tz_offset_minutes"))

    // ---- the words that were looked up, and the user's own fonts (ADR 0039) ----
    val listMyWords = Endpoint("list_my_words", "GET", "/api/v1/me/words", setOf("q", "known", "limit", "offset"))
    val createMyWord = Endpoint("save_my_word", "POST", "/api/v1/me/words")
    val updateMyWord = Endpoint("update_my_word", "PATCH", "/api/v1/me/words/{id}")
    val deleteMyWord = Endpoint("delete_my_word", "DELETE", "/api/v1/me/words/{id}")
    val exportMyWords = Endpoint("export_my_words", "GET", "/api/v1/me/words/export", setOf("format"))
    val listMyFonts = Endpoint("list_my_fonts", "GET", "/api/v1/me/fonts")
    val uploadMyFont = Endpoint("upload_my_font", "POST", "/api/v1/me/fonts")
    val deleteMyFont = Endpoint("delete_my_font", "DELETE", "/api/v1/me/fonts/{id}")
    val getMyFontFile = Endpoint("get_my_font_file", "GET", "/api/v1/me/fonts/{id}/file")

    val getMyActivity = Endpoint("get_my_activity", "GET", "/api/v1/me/activity", setOf("year", "tz_offset_minutes"))
    val createPastReadReview = Endpoint("create_past_read_review", "POST", "/api/v1/works/{id}/journal-review")
    val putReadingGoal = Endpoint("put_reading_goal", "PUT", "/api/v1/me/reading-goals/{year}")
    val exportMyJournal = Endpoint("export_my_journal", "GET", "/api/v1/me/journal/export.md", setOf("year"))

    // ---- import of a reading history (ADR 0039) ----
    val previewImport = Endpoint("preview_import", "POST", "/api/v1/me/imports/preview", IMPORT_OPTIONS)
    val createImport = Endpoint("create_import", "POST", "/api/v1/me/imports", IMPORT_OPTIONS)
    val listImports = Endpoint("list_imports", "GET", "/api/v1/me/imports")
    val undoImport = Endpoint("undo_import", "DELETE", "/api/v1/me/imports/{id}")

    // ---- deleting books and the trash (ADR 0030) ----
    val listTrash = Endpoint("list_trash", "GET", "/api/v1/trash")
    val deleteItems = Endpoint("delete_items", "POST", "/api/v1/trash")
    val restoreTrashEntry = Endpoint("restore_trash_entry", "POST", "/api/v1/trash/{id}/restore")
    val deleteTrashEntry = Endpoint("delete_trash_entry", "DELETE", "/api/v1/trash/{id}")
    val emptyTrash = Endpoint("empty_trash", "DELETE", "/api/v1/trash")

    val findDeletedItems = Endpoint("find_deleted_items", "POST", "/api/v1/items/deleted")
    val listItemAnnotations = Endpoint("list_item_annotations", "GET", "/api/v1/items/{id}/annotations")

    val all =
        listOf(
            info,
            login,
            logout,
            me,
            checkInvite,
            redeemInvite,
            listWorks,
            listLibrary,
            listLibraryIds,
            getFacets,
            similarWorks,
            similarToSeries,
            myRecommendations,
            getWork,
            getCover,
            listContinue,
            getItem,
            getItemByFingerprint,
            listItemChapters,
            inStep,
            inStepSentences,
            listVoiceModels,
            installVoiceModel,
            removeVoiceModel,
            getAlignment,
            startAlignment,
            acceptAlignment,
            removeAlignment,
            listItemFiles,
            getFileContent,
            addListening,
            addReading,
            listItemPages,
            getItemPage,
            getProgress,
            putProgress,
            listSeries,
            getSeries,
            listDevices,
            getMyChanges,
            listProgress,
            putMyReview,
            deleteMyReview,
            listWorkReads,
            createRead,
            updateRead,
            deleteRead,
            createCollection,
            listCollections,
            updateCollection,
            updateWork,
            deleteCollection,
            moveCollection,
            setCollectionOrder,
            addCollectionWorks,
            removeCollectionWork,
            listCollectionWorks,
            hideWorks,
            showWorks,
            listWorkIds,
            listSeriesIds,
            listSeriesWorks,
            unhideWork,
            librarySummaries,
            getMySettings,
            updateMySettings,
            getMyLibraries,
            setMyLibraries,
            createItemBookmark,
            updateBookmark,
            deleteBookmark,
            createAnnotation,
            updateAnnotation,
            deleteAnnotation,
            exportAnnotations,
            listDictionaries,
            getDictionaryFile,
            getWorkMatch,
            searchCandidates,
            applyCandidate,
            markNoMatch,
            getCandidateCover,
            createClipping,
            updateClipping,
            deleteClipping,
            listMyClippings,
            getMyJournal,
            getJournalSummary,
            getMyStats,
            getMyActivity,
            listMyWords,
            createMyWord,
            updateMyWord,
            deleteMyWord,
            exportMyWords,
            listMyFonts,
            uploadMyFont,
            deleteMyFont,
            getMyFontFile,
            createPastReadReview,
            putReadingGoal,
            exportMyJournal,
            previewImport,
            createImport,
            listImports,
            undoImport,
            listTrash,
            deleteItems,
            restoreTrashEntry,
            deleteTrashEntry,
            emptyTrash,
            findDeletedItems,
            listItemAnnotations,
        )
}

/** The schema (components/schemas name) each wire type is decoded from or encoded to. */
object ApiSchemas {
    val all: Map<String, SerialDescriptor> =
        mapOf(
            "AccountSettings" to AccountSettingsDto.serializer().descriptor,
            "WordInfo" to WordDto.serializer().descriptor,
            "WordPage" to WordPageDto.serializer().descriptor,
            "CreateWordRequest" to CreateWordRequestDto.serializer().descriptor,
            "UpdateWordRequest" to UpdateWordRequestDto.serializer().descriptor,
            "FontInfo" to FontDto.serializer().descriptor,
            "InStep" to InStepDto.serializer().descriptor,
            "InStepTitle" to InStepTitleDto.serializer().descriptor,
            "InStepSentences" to SentencesDto.serializer().descriptor,
            "InStepChapter" to SentenceChapterDto.serializer().descriptor,
            "InStepSentence" to SentenceDto.serializer().descriptor,
            "VoiceModel" to VoiceModelDto.serializer().descriptor,
            "AlignmentStatus" to AlignmentDto.serializer().descriptor,
            "LibraryFilter" to LibraryFilterDto.serializer().descriptor,
            "GenreCount" to GenreCountDto.serializer().descriptor,
            "LanguageCount" to LanguageCountDto.serializer().descriptor,
            "FormatCount" to FormatCountDto.serializer().descriptor,
            "Facets" to FacetsDto.serializer().descriptor,
            "TagCount" to TagCountDto.serializer().descriptor,
            "ShelfCount" to ShelfCountDto.serializer().descriptor,
            "SimilarBooks" to SimilarBooksDto.serializer().descriptor,
            "SimilarBook" to SimilarBookDto.serializer().descriptor,
            "Recommendations" to RecommendationsDto.serializer().descriptor,
            "ExternalBook" to ExternalBookDto.serializer().descriptor,
            "SourceInfo" to SourceInfoDto.serializer().descriptor,
            "Because" to BecauseDto.serializer().descriptor,
            "DeletedItemsRequest" to DeletedItemsRequestDto.serializer().descriptor,
            "DeletedItems" to DeletedItemsDto.serializer().descriptor,
            "DeleteItemsRequest" to DeleteItemsRequestDto.serializer().descriptor,
            "TrashedFile" to TrashedFileDto.serializer().descriptor,
            "TrashEntry" to TrashEntryDto.serializer().descriptor,
            "TrashList" to TrashListDto.serializer().descriptor,
            "RestoredEntry" to RestoredEntryDto.serializer().descriptor,
            "EmptiedTrash" to EmptiedTrashDto.serializer().descriptor,
            "ServerInfo" to ServerInfoDto.serializer().descriptor,
            "Features" to FeaturesDto.serializer().descriptor,
            "LibraryPage" to LibraryPageDto.serializer().descriptor,
            "LibraryEntry" to LibraryEntryDto.serializer().descriptor,
            "LoginRequest" to LoginRequestDto.serializer().descriptor,
            "LoginResponse" to LoginResponseDto.serializer().descriptor,
            "InviteCodeRequest" to InviteCodeRequestDto.serializer().descriptor,
            "InviteCheckResponse" to InviteCheckDto.serializer().descriptor,
            "RedeemInviteRequest" to RedeemInviteRequestDto.serializer().descriptor,
            "UserInfo" to UserInfoDto.serializer().descriptor,
            "ContributorInfo" to ContributorDto.serializer().descriptor,
            "SeriesRef" to SeriesRefDto.serializer().descriptor,
            "WorkSummary" to WorkSummaryDto.serializer().descriptor,
            "WorkPage" to WorkPageDto.serializer().descriptor,
            "ItemInfo" to ItemInfoDto.serializer().descriptor,
            "WorkDetail" to WorkDetailDto.serializer().descriptor,
            "ContinueEntry" to ContinueEntryDto.serializer().descriptor,
            "ErrorBody" to ErrorBodyDto.serializer().descriptor,
            "ItemDetail" to ItemDetailDto.serializer().descriptor,
            "FingerprintMatch" to FingerprintMatchDto.serializer().descriptor,
            "ChapterInfo" to ChapterDto.serializer().descriptor,
            "FileInfo" to FileDto.serializer().descriptor,
            "ListeningRequest" to ListeningRequestDto.serializer().descriptor,
            "ListeningInfo" to ListeningInfoDto.serializer().descriptor,
            "ReadingRequest" to ReadingRequestDto.serializer().descriptor,
            "ReadingInfo" to ReadingInfoDto.serializer().descriptor,
            "PageInfo" to PageInfoDto.serializer().descriptor,
            "PagesResponse" to PagesResponseDto.serializer().descriptor,
            "ProgressInfo" to ProgressInfoDto.serializer().descriptor,
            "PutProgressRequest" to PutProgressRequestDto.serializer().descriptor,
            "ProgressConflict" to ProgressConflictDto.serializer().descriptor,
            "SeriesSummary" to SeriesSummaryDto.serializer().descriptor,
            "SeriesPage" to SeriesPageDto.serializer().descriptor,
            "SeriesWork" to SeriesWorkDto.serializer().descriptor,
            "SeriesDetail" to SeriesDetailDto.serializer().descriptor,
            "Completeness" to CompletenessDto.serializer().descriptor,
            "DeviceInfo" to DeviceInfoDto.serializer().descriptor,
            "ReviewInfo" to ReviewInfoDto.serializer().descriptor,
            "ReviewChange" to ReviewChangeDto.serializer().descriptor,
            "ReadInfo" to ReadInfoDto.serializer().descriptor,
            "ReadChange" to ReadChangeDto.serializer().descriptor,
            "CollectionChange" to CollectionChangeDto.serializer().descriptor,
            "CollectionWorkChange" to CollectionWorkChangeDto.serializer().descriptor,
            "HiddenChange" to HiddenChangeDto.serializer().descriptor,
            "BookmarkInfo" to BookmarkInfoDto.serializer().descriptor,
            "AnnotationChange" to AnnotationChangeDto.serializer().descriptor,
            "ChangesInfo" to ChangesInfoDto.serializer().descriptor,
            "ProgressSync" to ProgressSyncDto.serializer().descriptor,
            "ReviewRequest" to ReviewRequestDto.serializer().descriptor,
            "CreateReadRequest" to CreateReadRequestDto.serializer().descriptor,
            "CreateCollectionRequest" to CreateCollectionRequestDto.serializer().descriptor,
            "CollectionInfo" to CollectionInfoDto.serializer().descriptor,
            "WorkIds" to WorkIdsDto.serializer().descriptor,
            "HideRequest" to HideRequestDto.serializer().descriptor,
            "HideResponse" to HideResponseDto.serializer().descriptor,
            "ShowResponse" to ShowResponseDto.serializer().descriptor,
            "IdList" to IdListDto.serializer().descriptor,
            "SeriesWorksRequest" to SeriesWorksRequestDto.serializer().descriptor,
            "SeriesWorkIds" to SeriesWorkIdsDto.serializer().descriptor,
            "AddedWorks" to AddedWorksDto.serializer().descriptor,
            "CreateBookmarkRequest" to CreateBookmarkRequestDto.serializer().descriptor,
            "CreateAnnotationRequest" to CreateAnnotationRequestDto.serializer().descriptor,
            // The answers of the annotation routes: the same fields as a bookmark.
            "LibrarySummary" to LibrarySummaryDto.serializer().descriptor,
            "MyLibraries" to MyLibrariesDto.serializer().descriptor,
            "AnnotationInfo" to BookmarkInfoDto.serializer().descriptor,
            "DictionaryInfo" to DictionaryInfoDto.serializer().descriptor,
            "CandidateInfo" to CandidateDto.serializer().descriptor,
            "CandidateList" to CandidateListDto.serializer().descriptor,
            "WorkMatchInfo" to WorkMatchDto.serializer().descriptor,
            "ApplyRequest" to ApplyRequestDto.serializer().descriptor,
            "ClippingRect" to ClippingRectDto.serializer().descriptor,
            "ClippingInfo" to ClippingInfoDto.serializer().descriptor,
            "ClippingChange" to ClippingChangeDto.serializer().descriptor,
            "ClippingEntry" to ClippingEntryDto.serializer().descriptor,
            "ClippingPage" to ClippingPageDto.serializer().descriptor,
            "CreateClippingRequest" to CreateClippingRequestDto.serializer().descriptor,
            "ReadWork" to ReadWorkDto.serializer().descriptor,
            "JournalProgress" to JournalProgressDto.serializer().descriptor,
            "JournalEntry" to JournalEntryDto.serializer().descriptor,
            "UnreadReview" to UnreadReviewDto.serializer().descriptor,
            "JournalPage" to JournalPageDto.serializer().descriptor,
            "JournalSummary" to JournalSummaryDto.serializer().descriptor,
            "MonthCount" to MonthCountDto.serializer().descriptor,
            "ScopeInfo" to ScopeInfoDto.serializer().descriptor,
            "GenreBooks" to GenreBooksDto.serializer().descriptor,
            "StatsInfo" to StatsInfoDto.serializer().descriptor,
            "ActivityInfo" to ActivityInfoDto.serializer().descriptor,
            "ActivityDay" to ActivityDayDto.serializer().descriptor,
            "RatedBook" to RatedBookDto.serializer().descriptor,
            "TopAuthor" to TopAuthorDto.serializer().descriptor,
            "PastReadRequest" to PastReadRequestDto.serializer().descriptor,
            "PastReadResponse" to PastReadResponseDto.serializer().descriptor,
            "ReadingGoal" to ReadingGoalDto.serializer().descriptor,
            "ReadingGoalRequest" to ReadingGoalRequestDto.serializer().descriptor,
            "ImportCounts" to ImportCountsDto.serializer().descriptor,
            "ImportLine" to ImportLineDto.serializer().descriptor,
            "ImportPreview" to ImportPreviewDto.serializer().descriptor,
            "ImportResult" to ImportResultDto.serializer().descriptor,
            "ImportInfo" to ImportInfoDto.serializer().descriptor,
            "ImportUndone" to ImportUndoneDto.serializer().descriptor,
        )
}
