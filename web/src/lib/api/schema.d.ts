// GENERATED from openapi.json by `npm run gen:api` (`just openapi`). DO NOT EDIT BY HAND.

export interface paths {
	'/api/v1/auth/devices': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The signed-in devices (sessions) of the current user, most recently used first. */
		get: operations['list_devices'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/devices/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Sign out one of your own devices. Deleting the current one is the same as logging out. */
		delete: operations['delete_device'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/login': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Sign in. Returns a token for `Authorization: Bearer` and sets the session cookie. */
		post: operations['login'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/logout': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Sign out the session making this request. */
		post: operations['logout'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/me': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The signed-in user. */
		get: operations['me'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/password': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		/** Change your own password. Every other device is signed out. */
		put: operations['change_password'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/continue': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Items the signed-in user has started and not finished, most recently read first. */
		get: operations['list_continue'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/files/{id}/content': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The bytes of a file.
		 * @description Supports `Range` (one range: `206` with `Content-Range`; `416` when it
		 *     does not fit), `If-Range`, `ETag` / `If-None-Match` and `Last-Modified` /
		 *     `If-Modified-Since`. Works as `<audio src>` with the session cookie.
		 */
		get: operations['get_file_content'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/info': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get: operations['info'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** One item with its work's title, credits and cover. */
		get: operations['get_item'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/chapters': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The chapters of an item, in order (empty when the file has none). */
		get: operations['list_item_chapters'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/files': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The files of an item in play order. */
		get: operations['list_item_files'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/listening': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Add a chunk of listening time (for the hours-listened stats). */
		post: operations['add_listening'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/progress': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The signed-in user's position in an item, or `null` if they have not started it. */
		get: operations['get_progress'];
		/** Save the signed-in user's position in an item. Last write wins by `updated_at`. */
		put: operations['put_progress'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/libraries': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All libraries. */
		get: operations['list_libraries'];
		put?: never;
		/** Add a library folder. The folder must exist and be readable. */
		post: operations['create_library'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/libraries/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/**
		 * Delete a library that has no items.
		 * @description A library with books is never deleted (its books, their
		 *     progress and reviews would go with it): change its folder instead, or remove it from the
		 *     database by hand.
		 */
		delete: operations['delete_library'];
		options?: never;
		head?: never;
		/** Rename a library, change its folder or its kind hint. */
		patch: operations['update_library'];
		trace?: never;
	};
	'/api/v1/libraries/{id}/scan': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Where the scan of a library stands: queued, running or idle, and what the last one found.
		 * @description Kept in memory: after a restart it is empty until the startup scan has run.
		 */
		get: operations['get_scan_status'];
		put?: never;
		/**
		 * Ask for a scan of the library.
		 * @description The scan runs in the background; this only records the request (202). Scans run one at a
		 *     time. A library that is already queued is not queued again, and a request made while it is
		 *     being scanned makes it scan once more afterwards. Follow it with `GET .../scan`.
		 */
		post: operations['scan_library'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/progress': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All of the signed-in user's progress rows stored at or after `since`. */
		get: operations['list_progress'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/setup': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Create the first admin. Works only while there are no users. */
		post: operations['setup'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/users': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All users. */
		get: operations['list'];
		put?: never;
		/** Create a user. */
		post: operations['create'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/users/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete a user and sign out all their devices. You cannot delete yourself or the last admin. */
		delete: operations['delete'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The works, ordered by title. */
		get: operations['list_works'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** One work with its authors and items. */
		get: operations['get_work'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/cover': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The cover of a work.
		 * @description Cache validators (`ETag`, `Last-Modified`) are sent, so browsers
		 *     revalidate with `If-None-Match` and get 304. Works as `<img src>` with the session cookie.
		 */
		get: operations['get_cover'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/healthz': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get: operations['healthz'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
}
export type webhooks = Record<string, never>;
export interface components {
	schemas: {
		/**
		 * Format: binary
		 * @description Placeholder schema for responses that are raw bytes.
		 */
		Binary: string;
		ChangePasswordRequest: {
			current: string;
			/** @description At least 8 characters. */
			new: string;
		};
		/** @description A chapter of an audiobook, or a table of contents entry of an EPUB. */
		ChapterInfo: {
			/** @description EPUB: the target inside the book. */
			href?: string | null;
			/** Format: int64 */
			position: number;
			/**
			 * Format: double
			 * @description Audiobooks: seconds from the start of the whole audiobook (the first file).
			 */
			start_s?: number | null;
			title: string;
		};
		/** @description One entry of the Continue row. */
		ContinueEntry: {
			authors: components['schemas']['ContributorInfo'][];
			/** @description `/api/v1/works/{id}/cover` when the work has a cover. */
			cover_url?: string | null;
			/**
			 * Format: double
			 * @description Audio: total length in seconds.
			 */
			duration_s?: number | null;
			/** Format: int64 */
			item_id: number;
			kind: components['schemas']['ItemKind'];
			/**
			 * Format: double
			 * @description 0 to 100.
			 */
			percent: number;
			/**
			 * Format: double
			 * @description Audio: seconds from the start.
			 */
			position_s?: number | null;
			subtitle?: string | null;
			title: string;
			/**
			 * Format: int64
			 * @description When the position was last updated (unix seconds).
			 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/** @description A person credited on a work. */
		ContributorInfo: {
			/** Format: int64 */
			id: number;
			name: string;
			role: components['schemas']['ContributorRole'];
		};
		/**
		 * @description What a person did on a work.
		 * @enum {string}
		 */
		ContributorRole: 'author' | 'narrator' | 'translator';
		/** @enum {string} */
		CoverSize: 'thumb' | 'full';
		CreateLibraryRequest: {
			kind_hint?: components['schemas']['LibraryKind'] | null;
			/** @description 1 to 100 characters. */
			name: string;
			/** @description Absolute path of an existing directory, as the server sees it. */
			root: string;
		};
		CreateUserRequest: {
			/** @description At least 8 characters. */
			password: string;
			role?: components['schemas']['Role'] | null;
			/** @description Letters, digits and `. _ - @ +`, 1 to 64 characters. Unique, ignoring case. */
			username: string;
		};
		/** @description A signed-in device (session) of the current user. */
		DeviceInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description True for the session making this request. */
			current: boolean;
			/** Format: int64 */
			id: number;
			/**
			 * Format: int64
			 * @description Unix seconds. Updated at most once a minute.
			 */
			last_seen: number;
			name: string;
		};
		/** @description The body of every error response. */
		ErrorBody: {
			/** @description Stable machine-readable code, e.g. `invalid_credentials`. */
			error: string;
			/** @description Human-readable explanation. */
			message: string;
		};
		/** @description One file of an item. */
		FileInfo: {
			/** @description The type `content_url` answers with, e.g. `audio/mpeg`. */
			content_type: string;
			/** @description `/api/v1/files/{id}/content` */
			content_url: string;
			/**
			 * Format: double
			 * @description Length in seconds (audio).
			 */
			duration_s?: number | null;
			/** Format: int64 */
			id: number;
			/** @description The file is not on disk (moved or deleted); it may come back. */
			missing: boolean;
			/** @description Relative to the library folder, e.g. `Dune/01.mp3`. */
			path: string;
			/**
			 * Format: int64
			 * @description Bytes.
			 */
			size: number;
			/**
			 * Format: int64
			 * @description Position of the track in an audiobook that has several files.
			 */
			track_no?: number | null;
		};
		/** @description Liveness check, used by Docker/TrueNAS. */
		Health: {
			status: string;
		};
		/** @description An item (one format of a work) with its work's title, credits and cover. */
		ItemDetail: {
			authors: components['schemas']['ContributorInfo'][];
			/** @description `/api/v1/works/{id}/cover` when the work has a cover. */
			cover_url?: string | null;
			/**
			 * Format: double
			 * @description Total length in seconds (audiobooks).
			 */
			duration_s?: number | null;
			/** Format: int64 */
			files_count: number;
			/** Format: int64 */
			id: number;
			kind: components['schemas']['ItemKind'];
			/** Format: int64 */
			library_id: number;
			/** @description All of its files are gone from the disk. */
			missing: boolean;
			/**
			 * Format: int64
			 * @description Page count (PDF and EPUB, when known).
			 */
			pages?: number | null;
			/** Format: int64 */
			work_id: number;
			work_title: string;
		};
		/** @description One format of a work. */
		ItemInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			added_at: number;
			/**
			 * Format: double
			 * @description Total length in seconds (audiobooks).
			 */
			duration_s?: number | null;
			/**
			 * Format: int64
			 * @description How many files it has (`GET /api/v1/items/{id}/files`).
			 */
			files_count: number;
			/** Format: int64 */
			id: number;
			kind: components['schemas']['ItemKind'];
			/** Format: int64 */
			library_id: number;
			/** @description The item's files are gone from the disk (they may come back, or be removed after 30 days). */
			missing: boolean;
			/**
			 * Format: int64
			 * @description Page count (PDF and EPUB, when known).
			 */
			pages?: number | null;
		};
		/**
		 * @description The format of an item.
		 * @enum {string}
		 */
		ItemKind: 'epub' | 'pdf' | 'audio';
		/** @description A library folder. */
		LibraryInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			/**
			 * Format: int64
			 * @description Items (books in one format) found in it, missing ones included. A library can be deleted
			 *     only when this is 0.
			 */
			item_count: number;
			kind_hint?: components['schemas']['LibraryKind'] | null;
			name: string;
			/** @description Absolute path of the folder inside the server's container, e.g. `/books`. */
			root: string;
		};
		/**
		 * @description What a library folder mostly holds. Only a hint for the scanner (ADR 0004).
		 * @enum {string}
		 */
		LibraryKind: 'ebooks' | 'audiobooks' | 'mixed';
		ListeningInfo: {
			/** Format: int64 */
			id: number;
			/** Format: int64 */
			item_id: number;
			/** Format: int64 */
			seconds: number;
			/** Format: int64 */
			started_at: number;
		};
		/** @description A chunk of listening time. */
		ListeningRequest: {
			/**
			 * @description Chosen by the client, at most 64 characters. Sending the same chunk again (a retry after
			 *     a timeout) with the same `client_id` does not count it twice.
			 */
			client_id?: string | null;
			/**
			 * Format: int64
			 * @description How long the chunk lasted, 1 to 3600 seconds.
			 */
			seconds: number;
			/**
			 * Format: int64
			 * @description When the chunk started, unix seconds (default: `seconds` before now). A time in the
			 *     future is stored as now.
			 */
			started_at?: number | null;
		};
		LoginRequest: {
			/**
			 * @description Shown in the list of sessions, e.g. "Pixel 8". Web clients may leave it out: the name is
			 *     then derived from the browser's User-Agent.
			 */
			device_name?: string | null;
			password: string;
			username: string;
		};
		/** @description A new session. */
		LoginResponse: {
			/**
			 * @description Send it as `Authorization: Bearer <token>`. Shown only once: the server keeps a hash.
			 *     Browsers also get it as the `moreader_session` cookie.
			 */
			token: string;
			user: components['schemas']['UserInfo'];
		};
		/** @description The `409` body of `PUT /api/v1/items/{id}/progress`: the stored position is newer. */
		ProgressConflict: {
			/** @description The row the server keeps. */
			current: components['schemas']['ProgressInfo'];
			/** @description Always `stale_progress`. */
			error: string;
			message: string;
		};
		/** @description Where a user is in one item. */
		ProgressInfo: {
			/**
			 * Format: int64
			 * @description When the server stored it (unix seconds). `GET /api/v1/progress?since=` filters on this.
			 */
			changed_at: number;
			/**
			 * Format: int64
			 * @description The session (device) that wrote it, if it still exists.
			 */
			device_id?: number | null;
			/** Format: int64 */
			item_id: number;
			/**
			 * @description A Readium Locator: `href`, `type`, `title`, `locations` (`progression` in the chapter,
			 *     `totalProgression`, `position`, `fragments`, and `cfi`, an EPUB CFI) and `text`. For a PDF
			 *     `locations.position` is the 1-based page. For audio: `{"file_id", "position_s" (whole
			 *     book), "offset_s" (in that file), "total_s"}`.
			 */
			locator: {
				[key: string]: unknown;
			};
			/**
			 * Format: double
			 * @description 0 to 100 over the whole item.
			 */
			percent: number;
			/**
			 * Format: double
			 * @description Audio only: seconds from the start of the whole audiobook.
			 */
			position_s?: number | null;
			/**
			 * Format: int64
			 * @description The client's time of this position (unix seconds): the newer one wins.
			 */
			updated_at: number;
		};
		/** @description The positions the server stored since a time: how a device syncs. */
		ProgressSync: {
			progress: components['schemas']['ProgressInfo'][];
			/**
			 * Format: int64
			 * @description The server's clock when it answered (unix seconds): pass it as `since` next time.
			 */
			server_time: number;
		};
		/** @description A position to store. */
		PutProgressRequest: {
			/** @description A JSON object, at most 16 KiB (see [`ProgressInfo::locator`]). */
			locator: {
				[key: string]: unknown;
			};
			/**
			 * Format: double
			 * @description 0 to 100 over the whole item. Send 100 when the end is reached.
			 */
			percent: number;
			/**
			 * Format: double
			 * @description Audio items only (required there): seconds from the start of the whole audiobook.
			 */
			position_s?: number | null;
			/**
			 * Format: int64
			 * @description When the reader was at this position, unix seconds.
			 */
			updated_at: number;
		};
		/**
		 * @description What a user may do.
		 * @enum {string}
		 */
		Role: 'admin' | 'user';
		/** @description The answer to a scan request. */
		ScanAccepted: {
			/** Format: int64 */
			library_id: number;
			/** @description Always `requested`: the scan runs in the background and this call does not wait for it. */
			status: string;
		};
		/** @description What a finished scan found. Counts of files unless it says items. */
		ScanCounts: {
			/**
			 * Format: int64
			 * @description New items that joined an existing work with the same ISBN or ASIN.
			 */
			attached_items: number;
			/**
			 * Format: int64
			 * @description Files edited in place.
			 */
			changed: number;
			/**
			 * Format: int64
			 * @description Problems with single files or folders; the scan carried on. Details are in the log.
			 */
			errors: number;
			/**
			 * Format: int64
			 * @description Items whose files are all missing now.
			 */
			items_missing: number;
			/**
			 * Format: int64
			 * @description Files that were not found and are now marked missing.
			 */
			missing: number;
			/**
			 * Format: int64
			 * @description Items the scanner could not decide about (they will go to the Inbox).
			 */
			needs_review: number;
			/** Format: int64 */
			new_files: number;
			/** Format: int64 */
			new_items: number;
			/**
			 * Format: int64
			 * @description Works created for new items.
			 */
			new_works: number;
			/**
			 * Format: int64
			 * @description Files and folders deliberately not read this time (still being copied, symlinked folder,
			 *     nested too deep). What was stored under them is left alone.
			 */
			not_read: number;
			/**
			 * Format: int64
			 * @description Files that were missing and are back.
			 */
			reappeared: number;
			/**
			 * Format: int64
			 * @description Files found under a new path (moved or renamed).
			 */
			relocated: number;
			/**
			 * Format: int64
			 * @description Scanned items left out (outside the library folder, or without files).
			 */
			skipped: number;
			/**
			 * Format: int64
			 * @description Files found where and as they were.
			 */
			unchanged: number;
		};
		/**
		 * @description Where a library's scan stands.
		 * @enum {string}
		 */
		ScanState: 'idle' | 'queued' | 'running';
		/** @description The scan status of one library. */
		ScanStatus: {
			/**
			 * @description Why the latest scan failed (for example the folder is not mounted). `null` when it
			 *     succeeded, or when none has finished.
			 */
			last_error?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds when the latest scan ended, successfully or not. `null` until one has.
			 */
			last_finished?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds when the latest scan started (it may still be running).
			 */
			last_started?: number | null;
			last_summary?: components['schemas']['ScanCounts'] | null;
			state: components['schemas']['ScanState'];
		};
		/** @description The series a work belongs to. */
		SeriesRef: {
			/** Format: int64 */
			id: number;
			/**
			 * Format: double
			 * @description Position in the series (can be fractional, e.g. 2.5), if known.
			 */
			index?: number | null;
			name: string;
		};
		/** @description Basic facts about the running server. */
		ServerInfo: {
			name: string;
			/**
			 * @description True while there are no users: clients should offer the first-run setup
			 *     (`POST /api/v1/setup`) instead of the login form.
			 */
			setup_required: boolean;
			version: string;
		};
		SetupRequest: {
			device_name?: string | null;
			/** @description At least 8 characters. */
			password: string;
			/** @description Letters, digits and `. _ - @ +`, 1 to 64 characters. */
			username: string;
		};
		/** @description Fields that are left out stay as they are. */
		UpdateLibraryRequest: {
			kind_hint?: components['schemas']['LibraryKind'] | null;
			name?: string | null;
			/**
			 * @description The mount point moved: the books keep their (relative) paths and are found under the new
			 *     folder. Same rules as when creating.
			 */
			root?: string | null;
		};
		/** @description A user as admins see them. */
		UserDetail: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			role: components['schemas']['Role'];
			username: string;
		};
		/** @description The signed-in user. */
		UserInfo: {
			/** Format: int64 */
			id: number;
			role: components['schemas']['Role'];
			username: string;
		};
		/** @description A work with everything the detail page needs. */
		WorkDetail: {
			asin?: string | null;
			authors: components['schemas']['ContributorInfo'][];
			cover_url?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			description?: string | null;
			/** Format: int64 */
			id: number;
			isbn?: string | null;
			items: components['schemas']['ItemInfo'][];
			/** @description Language code, e.g. `en`. */
			language?: string | null;
			series?: components['schemas']['SeriesRef'] | null;
			subtitle?: string | null;
			title: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
		};
		/** @description One page of the list of works. */
		WorkPage: {
			items: components['schemas']['WorkSummary'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many works match in all, not only on this page.
			 */
			total: number;
		};
		/** @description A work as the list shows it. */
		WorkSummary: {
			/** @description Everyone credited (authors, narrators, translators), in credit order. */
			authors: components['schemas']['ContributorInfo'][];
			/** @description `/api/v1/works/{id}/cover` when the work has a cover, else null. */
			cover_url?: string | null;
			/** Format: int64 */
			id: number;
			/** @description The formats this work is available in, without repeats. */
			kinds: components['schemas']['ItemKind'][];
			/** @description True if none of its files is on disk now (they went missing or were never found). */
			missing: boolean;
			series?: components['schemas']['SeriesRef'] | null;
			subtitle?: string | null;
			title: string;
		};
	};
	responses: never;
	parameters: never;
	requestBodies: never;
	headers: never;
	pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
	list_devices: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['DeviceInfo'][];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	delete_device: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Device id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Signed out */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Cookie request without X-Requested-With (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such device among yours */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	login: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['LoginRequest'];
			};
		};
		responses: {
			/** @description Signed in */
			200: {
				headers: {
					/** @description The `moreader_session` cookie */
					'Set-Cookie'?: string;
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['LoginResponse'];
				};
			};
			/** @description Malformed request */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Wrong username or password (`invalid_credentials`) */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too many failed attempts for this username and address, or from this address (`too_many_attempts`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description All password hashing slots are busy (`server_busy`); see `Retry-After` */
			503: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	logout: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Signed out; the cookie is cleared */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Cookie request without X-Requested-With (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	me: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['UserInfo'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	change_password: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ChangePasswordRequest'];
			};
		};
		responses: {
			/** @description Password changed; other sessions were signed out */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description The new password is too short or too long */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The current password is wrong (`wrong_password`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too many wrong attempts (`too_many_attempts`) */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description All password hashing slots are busy (`server_busy`); see `Retry-After` */
			503: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_continue: {
		parameters: {
			query?: {
				/** @description How many entries, 1 to 50 (default 12). */
				limit?: number;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ContinueEntry'][];
				};
			};
			/** @description Bad `limit` (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_file_content: {
		parameters: {
			query?: {
				/**
				 * @description `1` to ask for a download (`Content-Disposition: attachment`). Without it, audio and PDF
				 *     are shown inline, and so is EPUB for the web reader.
				 */
				download?: string;
			};
			header?: never;
			path: {
				/** @description File id (from `GET /api/v1/items/{id}/files`) */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The whole file */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/octet-stream': components['schemas']['Binary'];
				};
			};
			/** @description The requested byte range */
			206: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/octet-stream': components['schemas']['Binary'];
				};
			};
			/** @description Unchanged since `If-None-Match` / `If-Modified-Since` */
			304: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The stored path leads outside the library folder (`path_outside_library`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such file, or it is not on disk (`file_missing`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The range does not fit the file (`range_not_satisfiable`); `Content-Range: bytes *\/size` */
			416: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	info: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ServerInfo'];
				};
			};
			500: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_item: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ItemDetail'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_item_chapters: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ChapterInfo'][];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_item_files: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id (from `GET /api/v1/works/{id}`) */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['FileInfo'][];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	add_listening: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ListeningRequest'];
			};
		};
		responses: {
			/** @description Already stored (same `client_id`) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ListeningInfo'];
				};
			};
			/** @description Stored */
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ListeningInfo'];
				};
			};
			/** @description `seconds` outside 1..3600 or a bad `client_id` (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_progress: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The position, or null */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ProgressInfo'] | null;
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	put_progress: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['PutProgressRequest'];
			};
		};
		responses: {
			/** @description Stored; the row as saved */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ProgressInfo'];
				};
			};
			/** @description Invalid locator, percent or position (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The stored position is newer (`stale_progress`); `current` is the stored row */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ProgressConflict'];
				};
			};
		};
	};
	list_libraries: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['LibraryInfo'][];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	create_library: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateLibraryRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['LibraryInfo'];
				};
			};
			/** @description Bad name (`invalid_name`) or folder (`invalid_root`, `root_not_found`, `root_not_a_directory`, `root_not_readable`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	delete_library: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Library id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Deleted */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such library */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The library still has items (`library_not_empty`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	update_library: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Library id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateLibraryRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['LibraryInfo'];
				};
			};
			/** @description Bad name or folder (see `POST /api/v1/libraries`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such library */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_scan_status: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Library id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ScanStatus'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such library */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	scan_library: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Library id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			202: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ScanAccepted'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such library */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_progress: {
		parameters: {
			query?: {
				/**
				 * @description Only rows the server stored at or after this time (unix seconds; default 0 = all). Use the
				 *     `server_time` of the previous answer. A row stored in the same second is sent again:
				 *     merge by `updated_at`.
				 */
				since?: number;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ProgressSync'];
				};
			};
			/** @description Bad `since` (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	setup: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['SetupRequest'];
			};
		};
		responses: {
			/** @description The admin was created and is signed in */
			201: {
				headers: {
					/** @description The `moreader_session` cookie */
					'Set-Cookie'?: string;
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['LoginResponse'];
				};
			};
			/** @description Invalid username or password */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Setup is over: there already are users (`setup_complete`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description All password hashing slots are busy (`server_busy`); see `Retry-After` */
			503: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['UserDetail'][];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	create: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateUserRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['UserDetail'];
				};
			};
			/** @description Invalid username or password */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The username is taken (`username_taken`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description All password hashing slots are busy (`server_busy`); see `Retry-After` */
			503: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	delete: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description User id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Deleted */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin (`admin_required`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such user */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It is you (`cannot_delete_self`) or the last admin (`last_admin`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_works: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50; larger values are lowered to 200). */
				limit?: number;
				/** @description How many works to skip (default 0). */
				offset?: number;
				/**
				 * @description Search: every word must appear in the title, subtitle or a credited person's name,
				 *     ignoring case (letters beyond ASCII are case-folded in names only).
				 */
				q?: string;
				/** @description Only works that have an item in this library. */
				library_id?: number;
				/** @description Only works that have an item in this format. */
				kind?: components['schemas']['ItemKind'];
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WorkPage'];
				};
			};
			/** @description Bad query parameter (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_work: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WorkDetail'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such work */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_cover: {
		parameters: {
			query?: {
				/** @description `thumb` (about 300 px wide, JPEG) or `full` (default). */
				size?: components['schemas']['CoverSize'];
			};
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The image (`image/jpeg`, `image/png`, `image/webp` or `image/gif`) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'image/*': components['schemas']['Binary'];
				};
			};
			/** @description Unchanged since `If-None-Match` / `If-Modified-Since` */
			304: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Bad `size` (`invalid_request`) */
			400: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not signed in */
			401: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such work, or it has no cover (`no_cover`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	healthz: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['Health'];
				};
			};
		};
	};
}
