// GENERATED from openapi.json by `npm run gen:api` (`just openapi`). DO NOT EDIT BY HAND.

export interface paths {
	'/api/v1/annotations/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete a highlight or bookmark. */
		delete: operations['delete_annotation'];
		options?: never;
		head?: never;
		/** Change the colour or the note. */
		patch: operations['update_annotation'];
		trace?: never;
	};
	'/api/v1/auth/app-passwords': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The signed-in user's app passwords, newest first. */
		get: operations['list_app_passwords'];
		put?: never;
		/**
		 * Create an app password for OPDS or KOReader sync. The secret is in the answer and nowhere else:
		 *     it cannot be shown again.
		 */
		post: operations['create_app_password'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/auth/app-passwords/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Revoke an app password: the app that used it is signed out at its next request. */
		delete: operations['delete_app_password'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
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
		/**
		 * Sign out all your devices at once, or all but this one. App passwords are not sessions: they
		 *     stay until you revoke them.
		 */
		delete: operations['sign_out_everywhere'];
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
		/** Change your own password. Every other device is signed out; app passwords keep working. */
		put: operations['change_password'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/bookmarks/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete a bookmark. */
		delete: operations['delete_bookmark'];
		options?: never;
		head?: never;
		/** Change the note or the colour of a bookmark. */
		patch: operations['update_bookmark'];
		trace?: never;
	};
	'/api/v1/candidates/cover': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The cover image of a candidate, fetched by the server (never by the browser). Only for
		 *     candidates the server has stored or found in a recent search. Each user can have 300 covers
		 *     that are not cached fetched in 5 minutes.
		 */
		get: operations['get_candidate_cover'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/clippings/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * One clipping with its book and the exact place: what a link to a clipping
		 *     (`/journal/clippings/<id>`) needs to show it and to open the reader there.
		 */
		get: operations['get_clipping'];
		put?: never;
		post?: never;
		/** Delete a clipping. */
		delete: operations['delete_clipping'];
		options?: never;
		head?: never;
		/** Change the note, the rectangle of a region, or the start and length of a moment. */
		patch: operations['update_clipping'];
		trace?: never;
	};
	'/api/v1/collections': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your folders and the ones other users shared. Yours come first (tree order: by parent, then
		 *     position, then name), then the others by owner.
		 */
		get: operations['list_collections'];
		put?: never;
		/** Make a folder. */
		post: operations['create_collection'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/collections/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** One folder you can read. */
		get: operations['get_collection'];
		put?: never;
		post?: never;
		/** Delete one of your folders and everything inside it. The works stay in the library. */
		delete: operations['delete_collection'];
		options?: never;
		head?: never;
		/** Change one of your folders (not its place in the tree: see `POST .../move`). */
		patch: operations['update_collection'];
		trace?: never;
	};
	'/api/v1/collections/{id}/move': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Move one of your folders (with everything inside it) under another, or to the top. It becomes
		 *     the last of its new siblings.
		 */
		post: operations['move_collection'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/collections/{id}/order': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		/**
		 * Set the order of a reading list. The listed works come first, in this order; works of the
		 *     folder that are not listed follow in their old order. Only for a folder with `ordered`.
		 */
		put: operations['set_collection_order'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/collections/{id}/works': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The works in a folder you can read: only the ones you may access. A smart folder is evaluated
		 *     now, for you.
		 */
		get: operations['list_collection_works'];
		put?: never;
		/**
		 * Put works in one of your (normal) folders, at the end. Every id must be a work you can see,
		 *     or nothing is added (404).
		 */
		post: operations['add_collection_works'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/collections/{id}/works/{work_id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Take a work out of one of your folders. */
		delete: operations['remove_collection_work'];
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
		/**
		 * What the signed-in user goes on with, most recently read first: one entry for each series and for
		 *     each book of none, of the last 14 days, and always the 3 latest. Of a series it is the volume read
		 *     last; when that one is finished, the volume after it (`next`).
		 */
		get: operations['list_continue'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/dictionaries': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The installed dictionaries. */
		get: operations['list_dictionaries'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/dictionaries/{lang}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete an installed dictionary (admin only). The copies on phones stay. */
		delete: operations['delete_dictionary'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/dictionaries/{lang}/file': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The whole dictionary, an SQLite database (the schema is in ADR 0020), for offline use. It has
		 *     an `ETag`: send `If-None-Match` to fetch it again only after it was rebuilt.
		 */
		get: operations['download_dictionary'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/dictionaries/{lang}/lookup': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Look a selection up: as an expression first, then word by word. */
		get: operations['lookup_dictionary'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/dictionary-jobs': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** What can be installed and how the installation is going (admin only). */
		get: operations['get_dictionary_setup'];
		put?: never;
		/** Install or rebuild a dictionary in the background (admin only). */
		post: operations['start_dictionary_job'];
		/** Stop the running job; what was installed before stays (admin only). */
		delete: operations['cancel_dictionary_job'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/facets': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The genres, formats, languages and tags of the books you can see, and your folders, with counts. */
		get: operations['get_facets'];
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
	'/api/v1/files/{id}/send': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Mail a file to one of your e-readers (EPUB, PDF, MOBI or AZW3 only). */
		post: operations['send_file_to_ereader'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/filters/validate': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Check a filter without saving it, and count what it matches for you.
		 * @description Fields: `kind` (`epub pdf audio comic mobi fb2`), `library_id`, `author`, `narrator`,
		 *     `series` (a name or an id), `genre`, `tag` (these two and `language` also take a list: any of
		 *     them), `language`, `age_rating` (`"Teen"`,
		 *     `{"max": "Teen"}` or `"unrated"`), `read_status` (`unread want reading finished abandoned`),
		 *     `rating` (`{"min": 1..10, "max": 1..10}` in half stars, or `"none"`), `finished_on` and
		 *     `added_at` (`{"from": "2026-01-01", "to": "2026-12-31"}`), `has_progress`, `in_collection`
		 *     (a folder id or a list) and `text`. Combine them with `{"all": [...]}` and `{"any": [...]}`. A bad
		 *     filter is answered with `valid: false`, not an HTTP error.
		 */
		post: operations['validate_filter'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/genres': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The genres of the books you can see, with counts. */
		get: operations['list_genres'];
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
	'/api/v1/invite/check': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Whether an invite code can still be used. No sign-in. */
		post: operations['check_invite'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/invite/redeem': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Create an account with an invite, and sign it in as `POST /api/v1/auth/login` does. The invite
		 *     is used up; a refused name or password leaves it as it was. No sign-in.
		 */
		post: operations['redeem_invite'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/invites': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Open, used and expired invites, newest first. Used and expired ones are deleted after 30 days. */
		get: operations['list_invites'];
		put?: never;
		/** Create an invite link. The code is in this answer only: the server keeps a hash. */
		post: operations['create_invite'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/invites/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Revoke an invite that has not been used. */
		delete: operations['revoke_invite'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/by-fingerprint/{fingerprint}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The item that has a file with this content fingerprint, among those the user may see. */
		get: operations['get_item_by_fingerprint'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/deleted': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Which of these items were deleted from the library?
		 * @description For a client with a copy of a book that the server does not find any more. If the book was
		 *     deleted (ADR 0030; it is in the trash or gone for good), its reader may keep the copy. An id
		 *     that is not in the answer is of an item that is there, that never existed, or that you may not
		 *     see (any more): then the copy has to go.
		 */
		post: operations['find_deleted_items'];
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
	'/api/v1/items/{id}/annotations': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your highlights and bookmarks of an item, in reading order. */
		get: operations['list_item_annotations'];
		put?: never;
		/** Highlight a passage of an ebook, or bookmark a place in an ebook, comic or audiobook. */
		post: operations['create_item_annotation'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/bookmarks': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The bookmarks you made in an item, by page. */
		get: operations['list_item_bookmarks'];
		put?: never;
		/**
		 * Bookmark a page of a comic. One bookmark per page: bookmarking a page again returns the
		 *     existing one (with the new note or colour) and status 200.
		 */
		post: operations['create_item_bookmark'];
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
	'/api/v1/items/{id}/clippings': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Keep a quote, a region, a page or a moment of a book. */
		post: operations['create_clipping'];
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
	'/api/v1/items/{id}/pages': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The pages of the comic in an item. */
		get: operations['list_item_pages'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/pages/{index}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** One page of a comic: the image. */
		get: operations['get_item_page'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/pages/{index}/hide': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Hide a page, in every comic of the series that has the same picture. */
		post: operations['hide_item_page'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/pages/{index}/show': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Show a hidden page again, in every comic of the series that has the same picture. */
		post: operations['show_item_page'];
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
	'/api/v1/items/{id}/reading': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Add a chunk of reading time (for the hours-read stats and the calendar). */
		post: operations['add_reading'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/items/{id}/split': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Move an item (one format of a book) to a new work that starts as a copy of its metadata. For
		 *     when a scan put two different books together. The old work keeps its other items, and its
		 *     ratings, reviews and reads (they cannot be told apart per book); reading progress moves with
		 *     the item.
		 */
		post: operations['split_item'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/koreader/progress': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The KOReader sync positions of the signed-in user, most recent first, each linked to the item
		 *     it belongs to when the file's hash is known. Hashes of new files are computed on demand, in the
		 *     background when there are many: the first call after a big scan may need repeating.
		 */
		get: operations['list_koreader_progress'];
		put?: never;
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
	'/api/v1/libraries/summary': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The libraries without their folders, for any signed-in user (a library filter in the clients). */
		get: operations['list_library_summaries'];
		put?: never;
		post?: never;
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
		 *
		 *     A scan reads only the files that are new or whose size or time changed; `full=true` reads
		 *     every file (after a new version of the server, or a file changed without its time).
		 */
		post: operations['scan_library'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/library': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The books and series, ordered by title.
		 * @description As `GET /api/v1/works`, but two or more matching books of one series are one series entry, and
		 *     each word of `q` may also be in the name of the series. A series sorts among the books by its
		 *     name (`title`), the author of its first matching book (`author`), its newest matching book
		 *     (`added`, `published`), your best rating (`rating`) or your latest read (`last_read`);
		 *     `series` lists the series by name, then the other books by title.
		 *
		 *     `shelf` needs exactly one folder in the filter (`in_collection`, on its own or in the outermost
		 *     `all`) and lists its books in the folder's order, every one as a book, without series entries.
		 */
		get: operations['list_library'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/library/ids': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * The ids of all the books that match, in the order of the entries, the books of a series
		 *     together in reading order (at most 10,000).
		 */
		get: operations['list_library_ids'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/activity': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The days you read or listened in a year. */
		get: operations['get_my_activity'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/annotations': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All your highlights and bookmarks, newest first. */
		get: operations['list_my_annotations'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/changes': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your reviews and reads changed at or after `since` (unix seconds), deleted ones included as
		 *     tombstones, oldest change first.
		 * @description To sync, remember `server_time` of an answer and send it as `since` the next time. It is
		 *     already 5 seconds behind the server's clock, so a write that was still in flight is not
		 *     missed; `since` is inclusive and a row that comes again is harmless (apply it by `work_id` for
		 *     reviews and by `id` for reads; the newest `updated_at` wins).
		 *
		 *     **Access changes**: this feed only carries what you may see *now*. When an admin changes your
		 *     access (libraries, age limit, role), what became forbidden cannot be told as a deletion, so the
		 *     answer has `resync: true` and is complete (as for `since=0`): drop what you hold from this feed
		 *     and replace it. See `resync`.
		 *
		 *     **A restored database** (ADR 0038): when `since` is from a time that this database does not know,
		 *     the answer has `restored` and is complete too. See there.
		 */
		get: operations['get_my_changes'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/clippings': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All your clippings, newest first. */
		get: operations['list_my_clippings'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/ereaders': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your saved e-readers, oldest first. */
		get: operations['list_ereaders'];
		put?: never;
		/** Save an e-reader address (at most 10; the same address twice is refused). */
		post: operations['create_ereader'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/ereaders/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Forget an e-reader. */
		delete: operations['delete_ereader'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/fonts': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your fonts. */
		get: operations['list_my_fonts'];
		put?: never;
		/** Upload a font. At most 10 per account. */
		post: operations['upload_my_font'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/fonts/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete a font of yours. */
		delete: operations['delete_my_font'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/fonts/{id}/file': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The bytes of a font of yours. It never changes, so it can be kept for a year. */
		get: operations['get_my_font_file'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/hidden': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The works you hid, by title (with `hidden: true`). */
		get: operations['list_hidden_works'];
		put?: never;
		/** Hide works for you. Every id must be a work you can see, or nothing is hidden (404). */
		post: operations['hide_works'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/hidden/remove': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Show works again. Every id must be a work you can see, or nothing changes (404); works that
		 *     are not hidden are ignored.
		 */
		post: operations['unhide_works'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/hidden/{work_id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Show a work again. */
		delete: operations['unhide_work'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/imports': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your imports, newest first. */
		get: operations['list_imports'];
		put?: never;
		/** Import a file. Nothing that is there is overwritten, and the same file again adds nothing. */
		post: operations['create_import'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/imports/preview': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** What importing a file would do. The body is the CSV file; nothing is stored. */
		post: operations['preview_import'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/imports/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Take an import back, for 30 days. What was changed since stays. */
		delete: operations['undo_import'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/journal': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your Journal: the timeline of what you read, with your reviews, and what you are reading. */
		get: operations['get_my_journal'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/journal/export.md': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your Journal as a Markdown file: per book its reads, your rating and review, and your
		 *     clippings (quotes with notes, moments as timestamps, pages and regions by page number).
		 */
		get: operations['export_my_journal'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/journal/summary': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The numbers above the timeline. */
		get: operations['get_my_journal_summary'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/libraries': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The libraries you left out of your view. */
		get: operations['get_my_libraries'];
		/**
		 * Choose the libraries you do not want to see (the whole list; empty shows everything). Their
		 *     books leave your library, series, Continue row, search, smart folders and OPDS feeds, as
		 *     hidden works do. This is not access control: the books still open.
		 */
		put: operations['set_my_libraries'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/reading-goals/{year}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your reading goal for a year. */
		get: operations['get_reading_goal'];
		/** Set or remove your reading goal for a year. */
		put: operations['put_reading_goal'];
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/reads': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your reads, newest first (by the day they ended, else started, else were added). */
		get: operations['list_my_reads'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/recommendations': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Suggestions from the books you rated 4 stars or more. At most 20, of which at most 10 from
		 *     the library.
		 */
		get: operations['get_recommendations'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/settings': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your settings. */
		get: operations['get_my_settings'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		/** Change some of your settings. Answers with all of them. */
		patch: operations['update_my_settings'];
		trace?: never;
	};
	'/api/v1/me/stats': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your reading statistics for a year and for all time. */
		get: operations['get_my_stats'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/words': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your words, the latest look-up first. */
		get: operations['list_my_words'];
		put?: never;
		/**
		 * Keep a word you looked up. A word you have in that language already (compared without case) is
		 *     counted again and takes the newest sentence and place.
		 */
		post: operations['save_my_word'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/words/export': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** All your words as a file: CSV for a spreadsheet, or text for Anki. */
		get: operations['export_my_words'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/me/words/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete a word. */
		delete: operations['delete_my_word'];
		options?: never;
		head?: never;
		/** Mark a word as known or not. */
		patch: operations['update_my_word'];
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
	'/api/v1/quarantine': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The files no scan reads any more (they crashed or hung it), newest first (at most 200). */
		get: operations['list_quarantined'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/quarantine/{id}/retry': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Try a file that was set aside again.
		 * @description Removes it from the list and asks for a scan of its library, which reads it.
		 */
		post: operations['retry_quarantined_file'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/reads/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete one of your reads. */
		delete: operations['delete_read'];
		options?: never;
		head?: never;
		/** Change one of your reads. */
		patch: operations['update_read'];
		trace?: never;
	};
	'/api/v1/series': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The series, by name or as `sort` says. */
		get: operations['list_series'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/ids': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The ids of all the series that match, in the order of the list (at most 10,000). */
		get: operations['list_series_ids'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/works': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** The works of several series, to hide them or put them in a folder. */
		post: operations['list_series_work_ids'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** A series and its works. */
		get: operations['get_series'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/{id}/clippings': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your clippings of every volume of a series: the volumes in reading order, in a volume in the
		 *     order of the book.
		 */
		get: operations['list_series_clippings'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/{id}/repeated-pages': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The suggestions and decisions of a series. */
		get: operations['get_repeated_pages'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/series/{id}/similar': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Books like a whole series: as for one of its books, without the series itself and with one
		 *     book of any other series.
		 */
		get: operations['get_similar_to_series'];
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
		/**
		 * Create the first admin. Works only while there are no users, and only with the setup code of
		 *     this server.
		 */
		post: operations['setup'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/translate': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Translate a selection with the server's LibreTranslate. */
		post: operations['translate_text'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/trash': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** What is in the trash. */
		get: operations['list_trash'];
		put?: never;
		/**
		 * Delete items (books in one format).
		 * @description Their files move to the trash of their library, where they
		 *     stay for 30 days. The items disappear for every user at once; what people wrote about the book
		 *     stays in their Journal. All items are deleted or none. Not while a scan runs.
		 */
		post: operations['delete_items'];
		/** Delete everything in the trash for good, now. */
		delete: operations['empty_trash'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/trash/{id}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		post?: never;
		/** Delete an entry of the trash for good, now. */
		delete: operations['delete_trash_entry'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/trash/{id}/restore': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Put an entry of the trash back: its files where they were, and the book in the library with
		 *     everything everybody had on it.
		 */
		post: operations['restore_trash_entry'];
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
		/**
		 * Change a user's role, what they may see (libraries and age rating, ADR 0014) and whether they
		 *     may identify books (ADR 0022). It applies from the user's next request. The last admin cannot be demoted.
		 */
		patch: operations['update_user'];
		trace?: never;
	};
	'/api/v1/users/{id}/password': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Set a new password for another user, for one who forgot theirs. All their sessions are signed
		 *     out; their app passwords only if asked. Your own password is changed with
		 *     `PUT /api/v1/auth/password`.
		 */
		post: operations['reset_user_password'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/users/{id}/sign-out': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Sign another user out on all their devices (a lost phone). Their app passwords are revoked too
		 *     if asked. For your own devices there is `DELETE /api/v1/auth/devices`.
		 */
		post: operations['sign_out_user'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/voice-models': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The voice models, installed or not. */
		get: operations['list_voice_models'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/voice-models/{language}': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Download and install the model of a language. */
		post: operations['install_voice_model'];
		/** Remove an installed model, or stop its install. */
		delete: operations['remove_voice_model'];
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
	'/api/v1/works/duplicates': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Books that may be in the library twice.
		 * @description Grouped by the same files, the same ISBN or ASIN, or nearly the same title and an author in
		 *     common. Worked out from the database when asked; no file is read. Works you hid, gone and
		 *     trashed ones are left out.
		 */
		get: operations['list_duplicate_works'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/duplicates/different': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * These are not one book.
		 * @description Every pair of the works (or of the items) is remembered: "Find duplicates" does not show them
		 *     together again, and neither "Merge duplicate books" nor a scan joins them. A merge by hand
		 *     still does.
		 */
		post: operations['set_works_different'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/ids': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The ids of all the works that match, in the order of the list (at most 10,000). */
		get: operations['list_work_ids'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/link-duplicates': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Merge the works that are one book in two formats: same title (accents, case, punctuation and a
		 *     leading article aside) and an author in common, visible to the same users. Comics, different
		 *     volumes and subtitles, two editions of one format with different ISBNs, what was split by hand
		 *     and what a user rated or reviewed differently are left alone. Reads and folders move as in a merge by hand. Safe to repeat.
		 *     Not while a scan runs.
		 */
		post: operations['link_duplicate_works'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/merge': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Merge works: the items of the works in `from` move to `into`, and the emptied works are
		 *     deleted. `into` keeps its metadata (and takes the cover of a merged work if it has none).
		 *     Every user's rating/review and reads of the merged works move to `into` in the same transaction
		 *     (ADR 0006); when a user has a review of both, the newer one wins, and of two open reads
		 *     (`want`/`reading`) the stronger one stays. Finished and abandoned reads are all kept. Reading
		 *     progress belongs to the items, which move.
		 */
		post: operations['merge_works'];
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
		/**
		 * Edit a work by hand. Every field that is set becomes locked, so metadata matching leaves it
		 *     alone from now on (`unlock` hands fields back). Answers with the work as it is now.
		 * @description Admins only, except that who may identify books (ADR 0022) may send `genres`, `tags` and
		 *     `unlock` of those two, with nothing else, for a book they can see.
		 */
		patch: operations['edit_work'];
		trace?: never;
	};
	'/api/v1/works/{id}/alignment': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Where the alignment of a book stands. */
		get: operations['alignment'];
		put?: never;
		/** Start the alignment of a book, or do it again. */
		post: operations['start_alignment'];
		/** Stop the job, or remove its result: the chapters alone keep the two formats in step again. */
		delete: operations['remove_alignment'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/alignment/accept': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/** Use a doubtful alignment all the same. */
		post: operations['accept_alignment'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/annotations/export.md': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your highlights and bookmarks of a book as a Markdown file: title, authors, then per chapter
		 *     the quotes with their notes and dates; audiobook bookmarks as `h:mm:ss`.
		 */
		get: operations['export_work_annotations'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/apply': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Apply a candidate to a work: fills empty fields and overwrites the ones a person has not
		 *     locked (title, subtitle, description, series, language, year, ISBN/ASIN, authors, narrators),
		 *     downloads the cover unless it is locked, and marks the work `confirmed`. The candidate comes
		 *     from the stored ones or a recent search; the provider is asked for a fresh copy when it can be.
		 *     The library is shared, so this changes the book for everyone; who did it and when is recorded,
		 *     together with the change. Each user can apply 20 candidates in 5 minutes.
		 */
		post: operations['apply_candidate'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/candidates': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Search the providers by hand, for a work. `q`, `author` and `isbn` replace the work's own
		 *     title, author and ISBN/ASIN. Nothing is stored: pick a result with
		 *     `POST /api/v1/works/{id}/apply` (soon after, results are only kept in memory). Each user can
		 *     search 30 times in 5 minutes.
		 */
		get: operations['search_candidates'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/clippings': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your clippings of a book, newest first or in the order of the book, by kind. */
		get: operations['list_work_clippings'];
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
		/**
		 * Upload a cover image for a work. It replaces the current cover and is locked: metadata
		 *     matching never replaces it (unlock `cover` to allow that).
		 */
		post: operations['upload_cover'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/in-step': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Where the ebook and the audiobook of a book are the same. Of several copies: the pair the user
		 *     used last, else the first one that can be matched.
		 */
		get: operations['in_step'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/in-step/sentences': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The sentences and their times, for following the voice (ADR 0040, level 2). */
		get: operations['in_step_sentences'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/journal-review': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Write a review of a book that has no finished read: creates the read (of that month, or of
		 *     unknown date) and the review together. A review the book already has is replaced.
		 */
		post: operations['create_past_read_review'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/match': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Where a work stands in matching: its state, the stored candidates, where its files are and,
		 *     for admins, which of them the scanner set aside. Only the files you may access are listed.
		 */
		get: operations['get_work_match'];
		put?: never;
		/**
		 * Look the work up again at the providers (ISBN/ASIN first, then title and author) and apply
		 *     the best candidate if it is clearly right, else mark the work as needing review. Fields a person
		 *     locked are never changed. Works that were already confirmed are matched again too.
		 */
		post: operations['match_work'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/no-match': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		get?: never;
		put?: never;
		/**
		 * Say that a work has no match: it needs no review any more and the background job leaves it alone
		 *     (a manual match or `POST /api/v1/works/{id}/match` still works).
		 */
		post: operations['mark_no_match'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/reads': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** Your reads of a work, newest first. */
		get: operations['list_work_reads'];
		put?: never;
		/**
		 * Start, finish or plan a read of a work. A re-read is a new read; you can have only one
		 *     `want` or `reading` read per work at a time.
		 */
		post: operations['create_read'];
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/review': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Your review of a work, or `null` if you have not reviewed it. (Not a 404: every work page
		 *     asks, and a 404 would show up as an error in the browser console.)
		 */
		get: operations['get_my_review'];
		/** Write your review of a work (creates it or replaces it). */
		put: operations['put_my_review'];
		post?: never;
		/** Delete your review of a work. */
		delete: operations['delete_my_review'];
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/similar': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/**
		 * Books like this one: those of your library first, then others. At most 20, of which at most
		 *     10 from the library.
		 */
		get: operations['get_similar_books'];
		put?: never;
		post?: never;
		delete?: never;
		options?: never;
		head?: never;
		patch?: never;
		trace?: never;
	};
	'/api/v1/works/{id}/similar/{book_id}/cover': {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** The cover of a suggested book that is not in the library, fetched and cached by the server. */
		get: operations['get_similar_cover'];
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
		 * @description Your account's settings. A `null` language, appearance or translation language was never
		 *     chosen: each device then keeps what it does on its own.
		 */
		AccountSettings: {
			appearance?: components['schemas']['Appearance'] | null;
			/** @description The languages whose dictionaries you want on your devices. */
			dictionaries: string[];
			/**
			 * @description Keep the words that are looked up (on by default). Always sent; optional here because
			 *     older servers do not have it.
			 */
			keep_words?: boolean;
			library_filter?: components['schemas']['LibraryFilter'] | null;
			/** @description The default sort of the Library, as `sort` of `GET /api/v1/works`; null: by title. */
			library_sort?: string | null;
			/** @description False until the first-login setup was finished or skipped. */
			setup_done: boolean;
			/** @description The language to translate into, as a language code (`pt`). */
			translation_target?: string | null;
			ui_language?: components['schemas']['UiLanguage'] | null;
		};
		/** @description One day with something read or listened. */
		ActivityDay: {
			/** @description `YYYY-MM-DD` in your time zone. */
			date: string;
			/**
			 * Format: int64
			 * @description Seconds listened.
			 */
			listened_s: number;
			/**
			 * Format: int64
			 * @description Seconds read.
			 */
			read_s: number;
		};
		/**
		 * @description The days of a year, and your streaks. A day counts for a streak from one minute read and
		 *     listened together.
		 */
		ActivityInfo: {
			/**
			 * Format: int64
			 * @description Days in a row up to today (today does not break it before it is over). Not about `year`.
			 */
			current_streak: number;
			/** @description The days of the year with any time, oldest first. */
			days: components['schemas']['ActivityDay'][];
			/**
			 * Format: int64
			 * @description The longest streak with a day in `year`, counted whole: it may begin the year before.
			 */
			longest_streak: number;
			/** Format: int32 */
			year: number;
		};
		/** @description The answer of `POST /api/v1/collections/{id}/works`. */
		AddedWorks: {
			/**
			 * Format: int64
			 * @description How many were newly added (works that were already in it do not count).
			 */
			added: number;
		};
		/** @enum {string} */
		AlignmentState: 'none' | 'queued' | 'running' | 'done' | 'doubtful' | 'failed';
		/** @description Where "follow the voice" stands for one book. */
		AlignmentStatus: {
			/** @description Why the last job failed. */
			error: string | null;
			/** @description The language of the book (`en`, `pt`). */
			language: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			made_at: number | null;
			/**
			 * Format: double
			 * @description The share of the sentences that were found in the audio, 0 to 1.
			 */
			matched: number | null;
			model_installed: boolean;
			/** @description False: nothing can be done for this book, `reason` says why. */
			possible: boolean;
			/**
			 * Format: double
			 * @description 0 to 1 while running.
			 */
			progress: number | null;
			/** @description `no_pair`, `language` (not possible), or `stale` (a file changed since it was made). */
			reason: string | null;
			state: components['schemas']['AlignmentState'];
		};
		/** @description A highlight or bookmark in the changes feed. */
		AnnotationChange: components['schemas']['AnnotationInfo'] & {
			/** @description True: it was deleted. The other fields are then still the last known values. */
			deleted: boolean;
		};
		/**
		 * @description The colours of highlights.
		 * @enum {string}
		 */
		AnnotationColor: 'yellow' | 'green' | 'blue' | 'pink' | 'purple';
		/** @description An annotation and the book it is in. */
		AnnotationEntry: components['schemas']['AnnotationInfo'] & {
			/** @description The format it was made in. */
			item_kind: components['schemas']['ItemKind'];
			/** Format: int64 */
			work_id: number;
			work_title: string;
		};
		/** @description A highlight or a bookmark. */
		AnnotationInfo: {
			/**
			 * @description `yellow`, `green`, `blue`, `pink` or `purple`; always set on a highlight. (Comic bookmarks
			 *     made through `/bookmarks` can have any short text.)
			 */
			color?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description A UUID (chosen by the client when it creates it offline). */
			id: string;
			/** Format: int64 */
			item_id: number;
			/** @description `highlight` or `bookmark`. */
			kind: string;
			/**
			 * @description The Readium Locator (ebooks; a highlight's has `text.highlight`),
			 *     `{"type":"comic","page":n,"pages":count}` or `{"type":"audio","position_s":s,"file_id":f}`.
			 */
			locator: Record<string, never>;
			note?: string | null;
			/**
			 * Format: int64
			 * @description The page of a comic bookmark (the same as `locator.page`), else null.
			 */
			page?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
		};
		/**
		 * @description What an annotation is.
		 * @enum {string}
		 */
		AnnotationKind: 'highlight' | 'bookmark';
		/** @description One page of your annotations. */
		AnnotationPage: {
			items: components['schemas']['AnnotationEntry'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many there are in all.
			 */
			total: number;
		};
		/** @description An app password as listed (the secret itself is never shown again). */
		AppPasswordInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			/**
			 * Format: int64
			 * @description Unix seconds; updated at most once a minute. `null` if never used.
			 */
			last_used?: number | null;
			/** @description What the user called it, e.g. "Kobo". */
			name: string;
			purpose: components['schemas']['AppPurpose'];
		};
		/**
		 * @description What an app password may be used for.
		 * @enum {string}
		 */
		AppPurpose: 'opds' | 'kosync' | 'any';
		/**
		 * @description Light or dark.
		 * @enum {string}
		 */
		Appearance: 'system' | 'light' | 'dark';
		/** @description Which candidate to apply. */
		ApplyRequest: {
			external_id: string;
			provider: string;
		};
		/** @description A liked book behind a recommendation. */
		Because: {
			title: string;
			/** Format: int64 */
			work_id: number;
		};
		/**
		 * Format: binary
		 * @description Placeholder schema for responses that are raw bytes.
		 */
		Binary: string;
		/** @description A bookmark. */
		BookmarkInfo: {
			color?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description A UUID (chosen by the client when it creates it offline). */
			id: string;
			/** Format: int64 */
			item_id: number;
			/** @description `bookmark`. */
			kind: string;
			/** @description `{"type":"comic","page":n,"pages":count}`; `page` is 1-based. */
			locator: Record<string, never>;
			note?: string | null;
			/**
			 * Format: int64
			 * @description The page of a comic bookmark (the same as `locator.page`).
			 */
			page?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
		};
		/** @description A possible identity for a book, from one provider. */
		CandidateInfo: {
			asin?: string | null;
			authors: string[];
			/** @description Where to get the cover (through this server), or null when the provider has none. */
			cover_url?: string | null;
			/** @description Plain text, cut to 1000 characters. */
			description?: string | null;
			/** @description The id at that provider. */
			external_id: string;
			isbn?: string | null;
			language?: string | null;
			narrators: string[];
			/** @description The provider's name (`openlibrary`, `googlebooks`, `hardcover`, `audnexus`, `anilist` for comics). */
			provider: string;
			/** Format: int64 */
			published_year?: number | null;
			/**
			 * Format: double
			 * @description How well it fits the work, 0 to 1.
			 */
			score: number;
			series?: string | null;
			/** Format: double */
			series_index?: number | null;
			subtitle?: string | null;
			/** @description For a comic in a series, the title of the series. */
			title: string;
		};
		/** @description The result of a manual search. */
		CandidateList: {
			/** @description Best first. */
			candidates: components['schemas']['CandidateInfo'][];
			/** @description One line for each provider that failed, so an empty list can be told from an outage. */
			errors: string[];
		};
		ChangePasswordRequest: {
			current: string;
			/** @description At least 8 characters. */
			new: string;
		};
		/**
		 * @description Your reviews, reads, folders, hidden works, annotations and clippings that changed, and your
		 *     settings, for syncing a device.
		 */
		ChangesInfo: {
			annotations: components['schemas']['AnnotationChange'][];
			/**
			 * @description Your clippings (ADR 0023). Always sent; optional in the schema because older servers do
			 *     not have it.
			 */
			clippings?: components['schemas']['ClippingChange'][];
			collection_works: components['schemas']['CollectionWorkChange'][];
			collections: components['schemas']['CollectionChange'][];
			/**
			 * @description The libraries you chose not to see (`GET /api/v1/me/libraries`): the whole current list
			 *     every time, not only changes. Books only in these are left out of lists.
			 */
			hidden_libraries: number[];
			/**
			 * Format: int64
			 * @description Counts up whenever a comic page is hidden or shown (ADR 0039 slice 13). A client that keeps
			 *     page lists (`GET /api/v1/items/{id}/pages`, whose `hidden_revision` it was) asks for them
			 *     again when this is another number. Absent from older servers.
			 */
			hidden_pages_revision?: number;
			hidden_works: components['schemas']['HiddenChange'][];
			reads: components['schemas']['ReadChange'][];
			restored?: components['schemas']['RestoredInfo'] | null;
			/**
			 * @description True when an admin changed what you may see at or after the `since` you sent (libraries,
			 *     age limit, role). Entries that became forbidden are not sent as deletions, so a client must
			 *     **drop everything it holds from this feed** (reviews, reads, folders, folder entries, hidden
			 *     works, annotations, clippings; and its cached works, items, covers and downloads of books it can no
			 *     longer fetch) and take this answer instead: it is complete, as if `since` were 0. Then keep
			 *     `server_time` as usual. Always false for `since=0`.
			 */
			resync: boolean;
			reviews: components['schemas']['ReviewChange'][];
			/**
			 * Format: int64
			 * @description The server's clock 5 seconds back, unix seconds (the margin covers writes that were still
			 *     waiting for the database). Use it as `since` of the next call (see the endpoint).
			 */
			server_time: number;
			/** @description Your account's settings (`GET /api/v1/me/settings`): the current ones every time. */
			settings: components['schemas']['AccountSettings'];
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
		/** @description A book you have clippings of and never marked as read: a card without a reading status. */
		ClippedBook: {
			/**
			 * Format: int64
			 * @description When the newest clipping was made, unix seconds.
			 */
			clipped_at: number;
			/** @description Up to three, newest first. */
			clipping_previews: components['schemas']['ClippingPreview'][];
			/** Format: int64 */
			clippings: number;
			/** @description The day of the newest clipping (`YYYY-MM-DD`, UTC): where it is filed. */
			date: string;
			has_review: boolean;
			matched_clipping?: components['schemas']['ClippingPreview'] | null;
			/**
			 * Format: int64
			 * @description As `JournalEntry.position`.
			 */
			position: number;
			review?: components['schemas']['ReviewInfo'] | null;
			work: components['schemas']['ReadWork'];
		};
		/** @description A clipping in the changes feed. */
		ClippingChange: components['schemas']['ClippingInfo'] & {
			/** @description True: it was deleted. The other fields are then still the last known values. */
			deleted: boolean;
		};
		/** @description A clipping and the book it is from. */
		ClippingEntry: components['schemas']['ClippingInfo'] & {
			work: components['schemas']['ReadWork'];
		};
		/** @description A clipping and where it is. */
		ClippingInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description A UUID (chosen by the client when it creates it offline). Its address in the clients. */
			id: string;
			/**
			 * Format: int64
			 * @description The item its place is in; null once that file is gone (the text and note stay, but there
			 *     is nowhere to open).
			 */
			item_id?: number | null;
			item_kind?: components['schemas']['ItemKind'] | null;
			kind: components['schemas']['ClippingKind'];
			/**
			 * @description Where the reader opens: the Readium Locator of a quote (or of an image region in an
			 *     ebook), `{"type":"comic","page":n,"pages":count}` for a comic page or region (`page`
			 *     1-based, as in progress and bookmarks), `{"type":"audio","position_s":s}` for a moment;
			 *     null for a PDF page or region (use `page_index`).
			 */
			locator?: Record<string, never> | null;
			note?: string | null;
			/**
			 * Format: int64
			 * @description The page of a page or region, 0 is the first (the number of
			 *     `GET /api/v1/items/{id}/pages/{index}` for comics).
			 */
			page_index?: number | null;
			/**
			 * Format: double
			 * @description Where a moment starts, in seconds from the start of the whole audiobook.
			 */
			position_s?: number | null;
			/** @description The words of a quote (plain text), else null. */
			quote?: string | null;
			rect?: components['schemas']['ClippingRect'] | null;
			/** @description The highlight it was made from ("Save as clipping"), which may no longer exist. */
			source_highlight_id?: string | null;
			/**
			 * Format: double
			 * @description How long a moment is: it covers `position_s` to `position_s + span_s`.
			 */
			span_s?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/**
		 * @description What a clipping is.
		 * @enum {string}
		 */
		ClippingKind: 'quote' | 'region' | 'page' | 'moment';
		/**
		 * @description The order of a list of clippings.
		 * @enum {string}
		 */
		ClippingOrder: 'newest' | 'book';
		/** @description One page of clippings. */
		ClippingPage: {
			/** @description Newest first, or in the order of the book (`sort=book`). */
			items: components['schemas']['ClippingEntry'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many match in all.
			 */
			total: number;
		};
		/**
		 * @description A clipping in short, on a card of the Journal. Its clippings page is
		 *     `/journal/works/<work_id>/clippings`.
		 */
		ClippingPreview: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			id: string;
			/**
			 * Format: int64
			 * @description The file it is in; null once that file is gone.
			 */
			item_id?: number | null;
			item_kind?: components['schemas']['ItemKind'] | null;
			kind: components['schemas']['ClippingKind'];
			/** @description The same for the note. */
			note?: string | null;
			/**
			 * Format: int64
			 * @description The page of a page or region, 0 is the first.
			 */
			page_index?: number | null;
			/**
			 * Format: double
			 * @description Where a moment starts, in seconds.
			 */
			position_s?: number | null;
			rect?: components['schemas']['ClippingRect'] | null;
			/** @description The start of a quote; in `matched_clipping`, the words around the match. */
			text?: string | null;
		};
		/** @description A part of a page, as fractions (0 to 1) of its width and height, from the top left. */
		ClippingRect: {
			/** Format: double */
			h: number;
			/** Format: double */
			w: number;
			/** Format: double */
			x: number;
			/** Format: double */
			y: number;
		};
		/** @description A folder in the changes feed (yours only; folders you follow are read through the API). */
		CollectionChange: {
			/** Format: int64 */
			cover_work_id?: number | null;
			/** Format: int64 */
			created_at: number;
			/** @description True: it was deleted (with everything under it). */
			deleted: boolean;
			description?: string | null;
			/** @description The saved filter of a smart folder, as JSON. */
			filter?: Record<string, never> | null;
			/** Format: int64 */
			id: number;
			/** @description `folder` or `smart`. */
			kind: string;
			name: string;
			ordered: boolean;
			/** Format: int64 */
			parent_id?: number | null;
			/** Format: int64 */
			position: number;
			/** Format: int64 */
			updated_at: number;
			/** @description `private` or `shared`. */
			visibility: string;
		};
		/** @description A folder. */
		CollectionInfo: {
			cover_url?: string | null;
			/**
			 * Format: int64
			 * @description The work whose cover stands for the folder, if one was chosen (and you can see it).
			 */
			cover_work_id?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			description?: string | null;
			/** @description A smart folder's filter (see `POST /api/v1/filters/validate`); null for a normal folder. */
			filter?: Record<string, never> | null;
			/**
			 * Format: int64
			 * @description Only in a list with counts: how many of the works you finished.
			 */
			finished_count?: number | null;
			/** Format: int64 */
			id: number;
			kind: components['schemas']['CollectionKind'];
			/**
			 * Format: int64
			 * @description Only in a list with counts: how many of those works match `kind`, `filter` and
			 *     `library_id`.
			 */
			matching_count?: number | null;
			/** @description It is yours (you can change it). */
			mine: boolean;
			name: string;
			/** @description A reading list: its works keep the order they were put in (`PUT .../order`). */
			ordered: boolean;
			/** @description Who made it. */
			owner: string;
			/**
			 * Format: int64
			 * @description The folder it is in; null at the top. Always null for a folder that is not yours.
			 */
			parent_id?: number | null;
			/**
			 * Format: int64
			 * @description Its place among the folders next to it.
			 */
			position: number;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			visibility: components['schemas']['Visibility'];
			/**
			 * Format: int64
			 * @description How many works of a normal folder you can see in it; null for a smart folder (open it).
			 *     In a list with counts (see `GET /api/v1/collections`) it is set for smart folders too,
			 *     and follows `include_hidden` like the works list.
			 */
			work_count?: number | null;
		};
		/**
		 * @description What a folder holds.
		 * @enum {string}
		 */
		CollectionKind: 'folder' | 'smart';
		/** @description A folder of yours, as a work lists the ones it is in. */
		CollectionRef: {
			/** Format: int64 */
			id: number;
			name: string;
		};
		/** @description A work added to or removed from one of your folders. */
		CollectionWorkChange: {
			/** Format: int64 */
			added_at: number;
			/** Format: int64 */
			collection_id: number;
			/** @description True: it was removed from the folder. */
			deleted: boolean;
			/**
			 * Format: int64
			 * @description Its place in a reading list.
			 */
			position: number;
			/** Format: int64 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/** @description What there is of a series and what is missing (ADR 0039). */
		Completeness: {
			/**
			 * Format: int64
			 * @description How many different whole numbers you have; null when that is not certain.
			 */
			have?: number | null;
			/**
			 * @description Numbers (`5`) and ranges (`7–9`) you do not have: between the first and the last one, and
			 *     from 1 to the total of a finished series. Empty when that is not certain.
			 */
			missing: string[];
			status?: components['schemas']['SeriesStatus'] | null;
			/** Format: int64 */
			total_chapters?: number | null;
			/** Format: int64 */
			total_volumes?: number | null;
			unit?: components['schemas']['SeriesUnit'] | null;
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
			/** @description You hid the work (only listed with `include_hidden=true`). */
			hidden: boolean;
			/** Format: int64 */
			item_id: number;
			kind: components['schemas']['ItemKind'];
			/**
			 * @description The volume before this one was finished, and this one is to be opened at its beginning, also
			 *     when there is a place in it of an earlier reading. `percent` is 0, and `updated_at` is when
			 *     the volume before it was read.
			 */
			next: boolean;
			other?: components['schemas']['ContinueOther'] | null;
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
		/** @description The ebook of a book you listen to, or the audiobook of one you read. */
		ContinueOther: {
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
			/** Format: int64 */
			updated_at: number;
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
		/** @description What the multipart body for the cover looks like (documentation only). */
		CoverUpload: {
			/**
			 * Format: binary
			 * @description The image: JPEG, PNG, WebP or GIF, at most 8 MiB.
			 */
			file: string;
		};
		/** @description What `POST /api/v1/items/{id}/annotations` takes. */
		CreateAnnotationRequest: {
			color?: components['schemas']['AnnotationColor'] | null;
			/**
			 * @description A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
			 *     same id again is harmless (a retry).
			 */
			id?: string | null;
			kind: components['schemas']['AnnotationKind'];
			/**
			 * @description Where it is, at most 16 KiB; its shape depends on the item (see [`AnnotationInfo`]).
			 *     A highlight needs `text.highlight`, at most 4 KiB.
			 */
			locator: Record<string, never>;
			/** @description At most 10 KiB. */
			note?: string | null;
		};
		CreateAppPasswordRequest: {
			/** @description 1 to 100 characters, e.g. "Kobo" or "Moon+ Reader". */
			name: string;
			purpose: components['schemas']['AppPurpose'];
		};
		/** @description What `POST /api/v1/items/{id}/bookmarks` takes: the page, as `page` or as a comic `locator`. */
		CreateBookmarkRequest: {
			/** @description Up to 32 characters, e.g. `yellow`. */
			color?: string | null;
			/**
			 * @description A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
			 *     same id again is harmless (a retry).
			 */
			id?: string | null;
			/**
			 * @description `{"type":"comic","page":n,"pages":count}`. The server stores its own `pages` (the real
			 *     count of the comic) and refuses a `page` past the end.
			 */
			locator?: Record<string, never> | null;
			/** @description Up to 2000 characters. */
			note?: string | null;
			/**
			 * Format: int64
			 * @description The page, 1 to the number of pages. Give this or `locator`.
			 */
			page?: number | null;
		};
		/** @description What `POST /api/v1/items/{id}/clippings` takes. Send the fields of the kind and no others. */
		CreateClippingRequest: {
			/**
			 * @description A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
			 *     same id again is harmless (a retry).
			 */
			id?: string | null;
			kind: components['schemas']['ClippingKind'];
			/**
			 * @description `quote`: a Readium Locator with `href` and `text.highlight` (the words, at most 4 KiB), as
			 *     highlights store it; may be left out with `source_highlight_id`. `region` in an EPUB, MOBI
			 *     or FB2 (an image): a Locator with `href`. At most 16 KiB.
			 */
			locator?: Record<string, never> | null;
			/** @description At most 10 KiB. */
			note?: string | null;
			/**
			 * Format: int64
			 * @description `page`, and `region` of a comic or PDF: the page, 0 is the first.
			 */
			page_index?: number | null;
			/**
			 * Format: double
			 * @description `moment`: where it starts, seconds from the start of the whole audiobook.
			 */
			position_s?: number | null;
			rect?: components['schemas']['ClippingRect'] | null;
			/**
			 * @description `quote`: the highlight of this item being saved as a clipping. A second save of the same
			 *     highlight returns the first clipping.
			 */
			source_highlight_id?: string | null;
			/**
			 * Format: double
			 * @description `moment`: how long it is, more than 0 and at most 3600. Default 30.
			 */
			span_s?: number | null;
		};
		/** @description What `POST /api/v1/collections` takes. */
		CreateCollectionRequest: {
			/** @description Up to 5000 characters. */
			description?: string | null;
			/** @description A smart folder's filter (required for `smart`, refused for `folder`). */
			filter?: Record<string, never> | null;
			kind?: components['schemas']['CollectionKind'] | null;
			/** @description 1 to 200 characters. */
			name: string;
			/** @description Make it a reading list. Not for a smart folder. */
			ordered?: boolean | null;
			/**
			 * Format: int64
			 * @description The folder to put it in (one of yours, not a smart folder); absent or null for the top.
			 *     Folders nest at most 8 levels deep.
			 */
			parent_id?: number | null;
			visibility?: components['schemas']['Visibility'] | null;
		};
		/** @description What `POST /api/v1/me/ereaders` takes. */
		CreateEreaderRequest: {
			/** @description A mail address (at most 254 characters). */
			email: string;
			/** @description 1 to 100 characters. */
			name: string;
		};
		/**
		 * @description What `POST /api/v1/invites` takes. The limits are those of `PATCH /api/v1/users/{id}`; the new
		 *     account is always a `user`.
		 */
		CreateInviteRequest: {
			/** @description Works without an age rating stay visible under the limit. Default false with a limit. */
			allow_unrated?: boolean | null;
			/**
			 * Format: int32
			 * @description 1, 7 or 30.
			 */
			expires_in_days: number;
			library_access?: components['schemas']['LibraryAccess'] | null;
			/**
			 * @description The libraries of a `some` account (ids of existing libraries). Refused without
			 *     `library_access: "some"`.
			 */
			library_ids?: number[] | null;
			/** @description The age limit, one of the ratings of `GET /api/v1/info`. Absent or null: none. */
			max_age_rating?: string | null;
		};
		CreateLibraryRequest: {
			kind_hint?: components['schemas']['LibraryKind'] | null;
			/**
			 * @description Look its books up at the online metadata providers (default true). With false, their
			 *     titles, authors and ISBNs are never sent anywhere.
			 */
			metadata_lookups?: boolean | null;
			/** @description 1 to 100 characters. */
			name: string;
			/** @description Absolute path of an existing directory, as the server sees it. */
			root: string;
		};
		/** @description A new read. */
		CreateReadRequest: {
			/**
			 * @description `YYYY-MM-DD`, not before `started_on`. Not for `want` or `reading`. For `finished`, left
			 *     out means today (UTC): send your own date.
			 */
			finished_on?: string | null;
			format_hint?: components['schemas']['ReadFormat'] | null;
			/** @description `YYYY-MM-DD`, a real day. Not for `want`. */
			started_on?: string | null;
			status: components['schemas']['ReadStatus'];
		};
		CreateUserRequest: {
			/** @description At least 8 characters. */
			password: string;
			role?: components['schemas']['Role'] | null;
			/** @description Letters, digits and `. _ - @ +`, 1 to 64 characters. Unique, ignoring case. */
			username: string;
		};
		CreateWordRequest: {
			/**
			 * @description A UUID made by the client, so that a repeated upload counts once; the server makes one when
			 *     it is left out.
			 */
			id?: string | null;
			/** Format: int64 */
			item_id?: number | null;
			/** @description A language tag (`en`, `pt-BR`); `und` when the book does not say. */
			language: string;
			/** @description The place in the item; ignored without `item_id`. */
			locator?: Record<string, never> | null;
			/** @description At most 1,000 characters. */
			sentence?: string | null;
			/** @description At most 200 characters. */
			word: string;
		};
		/** @description A new app password. */
		CreatedAppPassword: components['schemas']['AppPasswordInfo'] & {
			/** @description The password to enter in the app. Shown only once: the server keeps a hash. */
			secret: string;
			/** @description The username to enter in the app (the same as the account's). */
			username: string;
		};
		/** @description A new invite. This is the only time its code is shown. */
		CreatedInvite: {
			allow_unrated: boolean;
			code: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			expires_at: number;
			/** Format: int64 */
			id: number;
			library_access: components['schemas']['LibraryAccess'];
			library_ids: number[];
			max_age_rating?: string | null;
			/** @description `/invite/<code>`: put the server's address in front to get the link. */
			path: string;
		};
		/**
		 * @description How much of a read's date is known.
		 * @enum {string}
		 */
		DatePrecision: 'day' | 'month' | 'unknown';
		DeleteItemsRequest: {
			/** @description The items to delete: 1 to 100, all of them or none. */
			item_ids: number[];
		};
		DeletedItems: {
			/** @description Those of them that were deleted, ascending. */
			item_ids: number[];
		};
		DeletedItemsRequest: {
			/** @description Items the client has a copy of and the server answered 404 for; at most 500. */
			item_ids: number[];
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
		/** @description A language a dictionary can be built for. */
		DictionaryChoice: {
			code: string;
			/** @description It can be downloaded from kaikki.org. */
			downloadable: boolean;
			name: string;
			/**
			 * Format: int64
			 * @description The size of the file on the server (`<config>/dictionaries/import/`), if there is one.
			 */
			server_file_bytes?: number | null;
		};
		/** @description A headword with one part of speech. */
		DictionaryEntry: {
			/** @description Part of speech (`noun`, `verb`, `adj`, ...). */
			pos: string;
			senses: components['schemas']['DictionarySense'][];
			/** @description In the `target` language; empty without one, or when the dictionary has none. */
			translations: string[];
			word: string;
		};
		/** @description An installed dictionary. */
		DictionaryInfo: {
			/** @description The credit to show with its text. */
			attribution: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			built_at: number;
			/** Format: int64 */
			entries: number;
			/**
			 * Format: int64
			 * @description Inflected forms.
			 */
			forms: number;
			/** @description The language of its words (`en`). */
			lang: string;
			license: string;
			/**
			 * Format: int64
			 * @description Entries of two or more words.
			 */
			phrases: number;
			/**
			 * Format: int64
			 * @description Size of the file in bytes.
			 */
			size: number;
			source: string;
			/** @description The languages it has translations into. */
			targets: string[];
			/**
			 * Format: int64
			 * @description Entries with translations (once per language).
			 */
			translations: number;
		};
		/** @description The running job, or how the last one ended. */
		DictionaryJob: {
			/** Format: int64 */
			downloaded_bytes: number;
			/**
			 * Format: int64
			 * @description Entries stored so far.
			 */
			entries: number;
			/** @description Why it failed. */
			error?: string | null;
			/** Format: int64 */
			finished_at?: number | null;
			lang: string;
			/**
			 * Format: int64
			 * @description Lines of the file read by the build.
			 */
			lines: number;
			source: components['schemas']['DictionaryJobSource'];
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			started_at: number;
			state: components['schemas']['DictionaryJobState'];
			targets: string[];
			/**
			 * Format: int64
			 * @description The size of the download, when the server of the file said it.
			 */
			total_bytes?: number | null;
		};
		/**
		 * @description What a job builds from.
		 * @enum {string}
		 */
		DictionaryJobSource: 'download' | 'server_file';
		/** @enum {string} */
		DictionaryJobState:
			'downloading' | 'building' | 'finishing' | 'cancelling' | 'done' | 'failed' | 'cancelled';
		/** @description A language code with its English name. */
		DictionaryLanguage: {
			code: string;
			name: string;
		};
		/** @description A meaning. */
		DictionarySense: {
			/** @description Up to two. */
			examples: string[];
			/** @description From the general to the specific meaning; usually one. */
			glosses: string[];
		};
		/** @description What can be installed, and the job. */
		DictionarySetup: {
			job?: components['schemas']['DictionaryJob'] | null;
			languages: components['schemas']['DictionaryChoice'][];
			/** @description Languages offered for translations. */
			targets: components['schemas']['DictionaryLanguage'][];
		};
		/**
		 * @description Give works, or items that are the same file, as not one book: exactly one of the two lists,
		 *     with 2 to 100 ids.
		 */
		DifferentRequest: {
			item_ids?: number[];
			work_ids?: number[];
		};
		/** @description Works that may be one book. A single work: two of its items are the same file. */
		DuplicateGroup: {
			/** @description One has only an ebook and another only an audiobook. */
			formats_differ: boolean;
			reason: components['schemas']['DuplicateReason'];
			works: components['schemas']['DuplicateWork'][];
		};
		/** @description One format of a copy. */
		DuplicateItem: {
			/** @description It can be deleted with `POST /api/v1/trash`. */
			deletable: boolean;
			/** Format: double */
			duration_s?: number | null;
			/** Format: int64 */
			id: number;
			kind: components['schemas']['ItemKind'];
			/** @description The language of the book it belongs to. */
			language?: string | null;
			library: string;
			/** Format: int64 */
			library_id: number;
			/** @description Its files are gone from the disk. */
			missing: boolean;
			/** Format: int64 */
			pages?: number | null;
			/** @description The file or folder, relative to the library folder. */
			path: string;
			/**
			 * Format: int64
			 * @description Set when another item has the very same files: equal for all of those.
			 */
			same_file?: number | null;
			/**
			 * Format: int64
			 * @description Bytes, all files together.
			 */
			size: number;
		};
		/** @description One page of groups, the surest first. */
		DuplicatePage: {
			groups: components['schemas']['DuplicateGroup'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many groups there are in all.
			 */
			total: number;
		};
		/**
		 * @description Why the works of a group may be one book.
		 * @enum {string}
		 */
		DuplicateReason: 'same_file' | 'same_id' | 'similar';
		/** @description One of the works of a group. */
		DuplicateWork: {
			asin?: string | null;
			authors: string[];
			/** Format: double */
			chapter_end?: number | null;
			/** Format: double */
			chapter_number?: number | null;
			cover_url?: string | null;
			/** Format: int64 */
			id: number;
			isbn?: string | null;
			items: components['schemas']['DuplicateItem'][];
			language?: string | null;
			/** Format: int64 */
			published_year?: number | null;
			series?: components['schemas']['SeriesRef'] | null;
			subtitle?: string | null;
			title: string;
			/**
			 * Format: double
			 * @description The last number of a file that holds several.
			 */
			volume_end?: number | null;
			/**
			 * Format: double
			 * @description Comics: the volume and chapter.
			 */
			volume_number?: number | null;
		};
		/** @description What emptying the trash did. */
		EmptiedTrash: {
			/** Format: int64 */
			deleted: number;
			/**
			 * Format: int64
			 * @description Entries that could not be deleted (their library does not allow it or cannot be written, or
			 *     their files cannot be found).
			 */
			kept: number;
		};
		/** @description A saved e-reader. */
		EreaderInfo: {
			/** Format: int64 */
			created_at: number;
			/** @description Its address, e.g. `someone_abc123@kindle.com`. */
			email: string;
			/** Format: int64 */
			id: number;
			/** @description What the user calls it, e.g. "Kindle Paperwhite". */
			name: string;
		};
		/** @description The body of every error response. */
		ErrorBody: {
			/** @description Stable machine-readable code, e.g. `invalid_credentials`. */
			error: string;
			/** @description Human-readable explanation. */
			message: string;
		};
		/** @description A book that is not in the library (as this user sees it). */
		ExternalBook: {
			authors: string[];
			/** @description A path on this server, or null. */
			cover_url?: string | null;
			/** @description Plain text, at most 4,000 characters, or null. */
			description?: string | null;
			/**
			 * Format: int64
			 * @description The provider's id: unique only together with `provider`.
			 */
			id: number;
			provider: components['schemas']['ExternalProvider'];
			/** Format: int64 */
			published_year?: number | null;
			title: string;
			/** @description The book's page on hardcover.app or anilist.co, as `provider` says. */
			url: string;
		};
		/**
		 * @description Who suggested a book that is not in the library.
		 * @enum {string}
		 */
		ExternalProvider: 'hardcover' | 'anilist';
		/** @description What can be chosen in the Library's filter, with counts. */
		Facets: {
			formats: components['schemas']['FormatCount'][];
			genres: components['schemas']['GenreCount'][];
			languages: components['schemas']['LanguageCount'][];
			/** @description Your own normal folders, by name, also those with a count of 0. Always sent, as `tags`. */
			shelves?: components['schemas']['ShelfCount'][];
			/**
			 * @description At most 50, most books first. Always sent; optional here because older servers do not have
			 *     it.
			 */
			tags?: components['schemas']['TagCount'][];
		};
		/** @description Optional features, switched on by the server's configuration. */
		Features: {
			/**
			 * @description Sentences in step: `GET /api/v1/works/{id}/in-step/sentences`, the alignment of a book and
			 *     the voice models (ADR 0040, level 2). Always sent; optional here because older servers do
			 *     not have it (absent means false).
			 */
			follow_voice?: boolean;
			/**
			 * @description `/api/v1/me/fonts`: fonts of one's own for the reader. Always sent; optional here because
			 *     older servers do not have it.
			 */
			fonts?: boolean;
			/**
			 * @description `/api/v1/me/imports` exists: a reading history from Goodreads or StoryGraph (ADR 0039).
			 *     Always sent; optional here because older servers do not have it.
			 */
			import?: boolean;
			/**
			 * @description `GET /api/v1/works/{id}/in-step` exists (ADR 0040). Always sent; optional here because
			 *     older servers do not have it (absent means false).
			 */
			in_step?: boolean;
			/**
			 * @description `GET /api/v1/library` and `GET /api/v1/library/ids` exist: the books and series in one
			 *     list (ADR 0034). Always sent; optional here because older servers do not have it (absent
			 *     means false).
			 */
			library_entries?: boolean;
			/**
			 * @description Books can be mailed to a saved e-reader (`POST /api/v1/files/{id}/send`): the admin set
			 *     the SMTP environment variables.
			 */
			send_to_ereader: boolean;
			/**
			 * @description Shelves (ADR 0036): `tags` and `shelves` in the facets and in the default filter, lists in
			 *     `tag` and `in_collection`, `sort=shelf`, and correcting genres and tags without being an
			 *     admin. Always sent; optional here because older servers do not have it.
			 */
			shelves?: boolean;
			/**
			 * @description `POST /api/v1/translate` works: the admin set `MOREADER_LIBRETRANSLATE_URL`. Always
			 *     sent; optional here because older servers do not have it (absent means false).
			 */
			translate?: boolean;
			/**
			 * @description `/api/v1/me/words`: the words that are looked up are kept (ADR 0039 slice 7). Always sent;
			 *     optional here because older servers do not have it.
			 */
			words?: boolean;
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
		/**
		 * @description A reading status of the Library's filter. "Not started" is `unread` and `want`.
		 * @enum {string}
		 */
		FilterStatus: 'unread' | 'want' | 'reading' | 'finished' | 'abandoned';
		/** @description A file of the library with the fingerprint that was asked for, and its item. */
		FingerprintMatch: {
			/** Format: int64 */
			file_id: number;
			/**
			 * Format: int64
			 * @description The size of the server's file in bytes (an MP3 with other tags has the same fingerprint and
			 *     another size).
			 */
			file_size: number;
			item: components['schemas']['ItemDetail'];
		};
		/** @description A font of yours. */
		FontInfo: {
			/** Format: int64 */
			created_at: number;
			/** @description `ttf`, `otf` or `woff2`. */
			format: string;
			/** Format: int64 */
			id: number;
			/** @description The family name from the font, or from the file's name; unique among your fonts. */
			name: string;
			/**
			 * Format: int64
			 * @description Bytes.
			 */
			size: number;
		};
		/** @description What the multipart body looks like (documentation only). */
		FontUpload: {
			/**
			 * Format: binary
			 * @description A TTF, OTF or WOFF2 file, at most 5 MiB.
			 */
			file: string;
		};
		/** @description A format and how many books have it. */
		FormatCount: {
			/** Format: int64 */
			count: number;
			kind: components['schemas']['ItemKind'];
		};
		/** @description A genre and how many books of it you finished. */
		GenreBooks: {
			/**
			 * Format: int64
			 * @description Finished reads of books with this genre (a book counts in each of its genres).
			 */
			books: number;
			slug: string;
		};
		/** @description A genre and how many books have it. */
		GenreCount: {
			/** Format: int64 */
			count: number;
			/** @description The slug (`fantasy`); its name is `genre.<slug>` in the message catalog. */
			slug: string;
		};
		/** @description The genres in use. */
		GenreList: {
			/** @description Most books first. Genres no book has are not listed. */
			items: components['schemas']['GenreCount'][];
		};
		/** @description Liveness check, used by Docker/TrueNAS. */
		Health: {
			status: string;
		};
		/** @description A work you hid or unhid. */
		HiddenChange: {
			/** Format: int64 */
			created_at: number;
			/** @description True: you unhid it. */
			deleted: boolean;
			/** Format: int64 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/** @description What `POST /api/v1/me/hidden` and `POST /api/v1/me/hidden/remove` take. */
		HideRequest: {
			/** @description The works to hide, at most 500. */
			work_ids: number[];
		};
		/** @description The answer of `POST /api/v1/me/hidden`. */
		HideResponse: {
			/**
			 * Format: int64
			 * @description How many were newly hidden (works you had already hidden do not count).
			 */
			hidden: number;
			/** @description The newly hidden ones: what undoing this request would show again. */
			work_ids: number[];
		};
		/** @description The ids of everything a list matches, in its order (for selecting all, ADR 0028). */
		IdList: {
			/** @description At most 10,000 of them. */
			ids: number[];
			/**
			 * Format: int64
			 * @description How many match in all.
			 */
			total: number;
		};
		ImportCounts: {
			/** Format: int64 */
			age_limit: number;
			/** Format: int64 */
			already_there: number;
			/**
			 * Format: int64
			 * @description Books that get something.
			 */
			books: number;
			/**
			 * Format: int64
			 * @description Lines matched with a book of the library that gets something.
			 */
			library: number;
			/** Format: int64 */
			lines: number;
			/**
			 * Format: int64
			 * @description Lines for books that are not in the library.
			 */
			new: number;
			/** Format: int64 */
			nothing: number;
			/** Format: int64 */
			reads: number;
			/** Format: int64 */
			reviews: number;
			/**
			 * Format: int64
			 * @description Books put on shelves (once per shelf).
			 */
			shelved: number;
			/**
			 * Format: int64
			 * @description Books with shelves that are not in the library, so are put on none.
			 */
			shelves_left_out: number;
			/** Format: int64 */
			unreadable: number;
		};
		ImportInfo: {
			/** Format: int64 */
			books: number;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			/** Format: int64 */
			reads: number;
			/** Format: int64 */
			reviews: number;
			/** Format: int64 */
			shelved: number;
			source: components['schemas']['ImportSource'];
			/**
			 * Format: int64
			 * @description Can be taken back until then; null once it cannot be.
			 */
			undo_until?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds; null while it stands.
			 */
			undone_at?: number | null;
		};
		ImportLine: {
			author?: string | null;
			/**
			 * Format: int64
			 * @description The line of the file it starts on.
			 */
			line: number;
			problem?: components['schemas']['ImportProblem'] | null;
			state: components['schemas']['ImportState'];
			title: string;
			/**
			 * Format: int64
			 * @description The book of the library it was matched with.
			 */
			work_id?: number | null;
			work_title?: string | null;
		};
		ImportPreview: {
			counts: components['schemas']['ImportCounts'];
			lines: components['schemas']['ImportLine'][];
			/** @description The folders that books would be put in. */
			shelves: string[];
			source: components['schemas']['ImportSource'];
		};
		/** @enum {string} */
		ImportProblem: 'no_title' | 'not_text' | 'broken';
		ImportResult: {
			counts: components['schemas']['ImportCounts'];
			/**
			 * Format: int64
			 * @description To take it back with; null when there was nothing to add.
			 */
			id?: number | null;
			source: components['schemas']['ImportSource'];
		};
		/** @enum {string} */
		ImportSource: 'goodreads' | 'storygraph';
		/** @enum {string} */
		ImportState: 'library' | 'new' | 'already_there' | 'nothing' | 'age_limit' | 'unreadable';
		ImportUndone: {
			/** Format: int64 */
			reads: number;
			/** Format: int64 */
			reviews: number;
			/** Format: int64 */
			shelved: number;
		};
		/** @description An ebook and its audiobook in step. */
		InStep: {
			/**
			 * @description `[seconds on the whole audiobook, index into chapters, progression in that file]`, in
			 *     order. Between two anchors a place is estimated in proportion; before the first and after
			 *     the last the two formats are not in step.
			 */
			anchors: number[][];
			/** Format: int64 */
			audio_item_id: number;
			/** @description The `href` of every file of the EPUB's spine. */
			chapters: string[];
			/** Format: int64 */
			ebook_item_id: number;
			/**
			 * Format: int64
			 * @description 1: an anchor for each chapter. 2: for each sentence.
			 */
			level: number;
			/** Format: int64 */
			made_at: number;
			/** @description The words of the places. */
			titles: components['schemas']['InStepTitle'][];
		};
		/** @description The sentences of one file of the EPUB. */
		InStepChapter: {
			/** @description Index into the map's `chapters`. */
			chapter: number;
			href: string;
			/** @description Characters of the chapter's text, what `offset` and `length` count in. */
			length: number;
			sentences: components['schemas']['InStepSentence'][];
		};
		/** @description A sentence of the ebook and when it is said. */
		InStepSentence: {
			/** Format: double */
			end: number;
			length: number;
			/** @description Characters into the chapter's text: the text of its `<body>` with white space collapsed. */
			offset: number;
			/**
			 * Format: double
			 * @description Seconds on the whole audiobook.
			 */
			start: number;
			/** @description The sentence as it is in the file, white space collapsed to one space. */
			text: string;
		};
		/** @description The sentences that were found in the audiobook, in the order of the book. */
		InStepSentences: {
			/** Format: int64 */
			audio_item_id: number;
			chapters: components['schemas']['InStepChapter'][];
			/** Format: int64 */
			ebook_item_id: number;
			/** Format: int64 */
			made_at: number;
		};
		/** @description The words of a place, from a moment on. */
		InStepTitle: {
			/** Format: double */
			seconds: number;
			title: string;
		};
		/** @description The code can be used. */
		InviteCheckResponse: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			expires_at: number;
		};
		/** @description What `POST /api/v1/invite/check` takes. */
		InviteCodeRequest: {
			code: string;
		};
		/** @description An invite as the admin's list shows it, without its code. */
		InviteInfo: {
			allow_unrated: boolean;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description The admin who made it. */
			created_by: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			expires_at: number;
			/** Format: int64 */
			id: number;
			library_access: components['schemas']['LibraryAccess'];
			library_ids: number[];
			max_age_rating?: string | null;
			status: components['schemas']['InviteStatus'];
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			used_at?: number | null;
			/** @description The account made with it, unless it was deleted. */
			used_by?: string | null;
		};
		/** @enum {string} */
		InviteStatus: 'open' | 'used' | 'expired';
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
			 * @description May you delete it (`POST /api/v1/trash`, ADR 0030): you are an admin, its library allows
			 *     it, and it is not a comic made of a folder of images. Absent from older servers (means
			 *     false).
			 */
			deletable?: boolean;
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
		ItemKind: 'epub' | 'pdf' | 'audio' | 'comic' | 'mobi' | 'fb2';
		/** @description One read in your Journal. Its address in the clients is `read.id` (`/journal?read=<id>`). */
		JournalEntry: {
			/** @description Up to three of them, newest first. */
			clipping_previews: components['schemas']['ClippingPreview'][];
			/**
			 * Format: int64
			 * @description How many clippings of the book you have.
			 */
			clippings: number;
			/**
			 * @description The day it is filed under (`YYYY-MM-DD`): when it ended, else started, else was added.
			 *     Null: unknown date, shown under "Earlier". With `read.date_precision` = `month`, only the
			 *     month counts.
			 */
			date?: string | null;
			/** @description The book has a review, on this entry or another: do not offer "Write a review". */
			has_review: boolean;
			matched_clipping?: components['schemas']['ClippingPreview'] | null;
			/**
			 * Format: int64
			 * @description The place of this entry among all matching entries (`items` and `clipped` together, 0 is
			 *     the newest): sort the two lists by it. 0 in `reading_now`.
			 */
			position: number;
			progress?: components['schemas']['JournalProgress'] | null;
			read: components['schemas']['ReadInfo'];
			review?: components['schemas']['ReviewInfo'] | null;
			work: components['schemas']['ReadWork'];
		};
		/** @description A page of your Journal. */
		JournalPage: {
			/**
			 * @description Only with `include_clipped=true`: the books on this page that have clippings and no
			 *     read. They share `total`, `limit` and `offset` with `items`; order both by `position`.
			 */
			clipped: components['schemas']['ClippedBook'][];
			/** @description Finished and abandoned reads, newest first; unknown dates last. A re-read is another entry. */
			items: components['schemas']['JournalEntry'][];
			/** Format: int64 */
			limit: number;
			/**
			 * Format: int64
			 * @description Where this page starts (with `read`, the page that read is on).
			 */
			offset: number;
			/** @description Books you are reading (open reads with status `reading`). The filters do not apply. */
			reading_now: components['schemas']['JournalEntry'][];
			/** @description Not paged. Empty when `year` or `status` is given. */
			reviews_without_read: components['schemas']['UnreadReview'][];
			/**
			 * Format: int64
			 * @description How many reads match in all.
			 */
			total: number;
			/** @description The years that have entries, newest first (for the year filter). */
			years: number[];
		};
		/** @description Where you are in a book you are reading: its most recently read item. */
		JournalProgress: {
			/** Format: int64 */
			item_id: number;
			item_kind: components['schemas']['ItemKind'];
			/**
			 * Format: double
			 * @description 0 to 100.
			 */
			percent: number;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
		};
		/** @description The stats strip of a year. The full charts are `GET /api/v1/me/stats`. */
		JournalSummary: {
			/**
			 * Format: double
			 * @description Mean rating, in stars, of the books finished that year; null without ratings.
			 */
			average_rating?: number | null;
			/**
			 * Format: int64
			 * @description Finished reads with a date in the year (a re-read counts again).
			 */
			books_finished: number;
			/** Format: int64 */
			distinct_works: number;
			/**
			 * Format: int64
			 * @description Your reading goal for the year (books), if you set one.
			 */
			goal?: number | null;
			/** Format: double */
			hours_listened: number;
			/**
			 * Format: double
			 * @description Hours the readers timed (ADR 0039).
			 */
			hours_read: number;
			/** Format: int64 */
			pages_read: number;
			/** Format: int64 */
			rating_count: number;
			/** Format: int32 */
			year: number;
		};
		/** @description A KOReader reading position and the book it belongs to, if known. */
		KoreaderProgress: {
			device: string;
			device_id: string;
			/** @description KOReader's name for the book: the hash of the file. */
			document: string;
			/**
			 * Format: int64
			 * @description The library file whose KOReader partial MD5 is `document`. `null` if no file of the library
			 *     has this hash (another book, or KOReader's "filename" matching method).
			 */
			file_id?: number | null;
			/** Format: int64 */
			item_id?: number | null;
			/**
			 * Format: double
			 * @description 0 to 1.
			 */
			percentage: number;
			/** @description KOReader's own position (an xpointer for EPUB, a page number for PDF). */
			progress: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			/** Format: int64 */
			work_id?: number | null;
		};
		/** @description A language and how many books have it. */
		LanguageCount: {
			/** @description The primary code (`en` also counts `en-GB`), as the `language` filter takes it. */
			code: string;
			/** Format: int64 */
			count: number;
		};
		/**
		 * @description Which libraries a user may use.
		 * @enum {string}
		 */
		LibraryAccess: 'all' | 'some';
		/** @description One card of the Library: exactly one of `work` and `series` is there. */
		LibraryEntry: {
			/**
			 * @description A series of which two or more books match; they are not listed on their own.
			 *     `matching_count` counts those.
			 */
			series?: components['schemas']['SeriesSummary'];
			/** @description A book: without a series, or the only one of its series that matches. */
			work?: components['schemas']['WorkSummary'];
		};
		/**
		 * @description The default filter of the Library (ADR 0026). Within a group any value matches, between
		 *     groups all must. An empty group does not filter. Values that no longer mean anything to you
		 *     (a genre that is gone, a library you lost) are left out of the answers.
		 */
		LibraryFilter: {
			formats?: components['schemas']['ItemKind'][];
			/** @description Genre slugs. */
			genres?: string[];
			/** @description Language codes (`en`). */
			languages?: string[];
			/** @description Library ids. */
			libraries?: number[];
			/** @description Only for who may identify books; false for everyone else. */
			needs_review?: boolean;
			/**
			 * @description Folder ids (your own or shared normal folders). Always in the answers of a server that has
			 *     shelves; a `PATCH` without it keeps what is stored.
			 */
			shelves?: number[];
			show_hidden?: boolean;
			statuses?: components['schemas']['FilterStatus'][];
			/** @description As `shelves`. */
			tags?: string[];
		};
		/** @description A library folder. */
		LibraryInfo: {
			/**
			 * @description Whether admins may delete books here (ADR 0030): the server then moves and deletes files
			 *     in the folder. False from older servers.
			 */
			allow_delete?: boolean;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			/**
			 * Format: int64
			 * @description Items (books in one format) found in it, missing ones and those in the trash included. A
			 *     library can be deleted only when this is 0.
			 */
			item_count: number;
			kind_hint?: components['schemas']['LibraryKind'] | null;
			/** @description Whether its books are looked up at the online metadata providers. */
			metadata_lookups: boolean;
			name: string;
			/** @description Absolute path of the folder inside the server's container, e.g. `/books`. */
			root: string;
		};
		/**
		 * @description What a library folder mostly holds. Only a hint for the scanner (ADR 0004).
		 * @enum {string}
		 */
		LibraryKind: 'ebooks' | 'audiobooks' | 'mixed' | 'comics';
		/** @description One page of the books and series. */
		LibraryPage: {
			items: components['schemas']['LibraryEntry'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many entries there are in all, not only on this page.
			 */
			total: number;
			/**
			 * Format: int64
			 * @description How many books match in all, those inside series entries included.
			 */
			work_total: number;
		};
		/** @description A library as any signed-in user may see it: no folder path (that is the admin's business). */
		LibrarySummary: {
			/** @description You chose not to see this library (`PUT /api/v1/me/libraries`). */
			hidden: boolean;
			/** Format: int64 */
			id: number;
			kind_hint?: components['schemas']['LibraryKind'] | null;
			name: string;
			/**
			 * Format: int64
			 * @description Works that have an item in this library: the `total` of `GET /api/v1/works?library_id=...`.
			 */
			work_count: number;
		};
		/** @description What merging the duplicates did. */
		LinkDuplicatesResponse: {
			/**
			 * Format: int64
			 * @description Groups of look-alike works that were left as they are (split by a person, edited by hand
			 *     on both sides, rated or reviewed differently, matching only in part, or a failed merge).
			 */
			kept_apart: number;
			/**
			 * Format: int64
			 * @description Works that were merged into another one.
			 */
			merged_works: number;
		};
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
		/** @description What a dictionary says about a selection. */
		LookupResponse: {
			attribution: string;
			lang: string;
			license: string;
			/**
			 * @description Entries of the whole selection: a word, or an expression ("kicked the bucket" gives "kick
			 *     the bucket"). Empty: the selection has no entry of its own.
			 */
			phrase: components['schemas']['DictionaryEntry'][];
			/** @description The selection as looked up (punctuation around the words removed). */
			query: string;
			target?: string | null;
			/** @description Each word on its own, for a selection of two or more words; else empty. */
			words: components['schemas']['WordLookup'][];
		};
		/** @description One file or folder of an item: where a book comes from. */
		MatchItem: {
			/**
			 * @description The first files (at most 5; audiobooks may have hundreds). Only their names for a user
			 *     who is not an admin.
			 */
			files: string[];
			/** Format: int64 */
			files_count: number;
			/** Format: int64 */
			id: number;
			kind: components['schemas']['ItemKind'];
			library: string;
			/**
			 * @description The file, or the folder of an audiobook, relative to the library folder. Only its name
			 *     for a user who is not an admin.
			 */
			path: string;
		};
		/** @description The answer of `POST /api/v1/works/{id}/match`. */
		MatchResponse: {
			/** @description What went wrong (`failed`), or which candidate was applied. */
			message?: string | null;
			result: components['schemas']['MatchResult'];
			/** @description The work as it is now. */
			work: components['schemas']['WorkDetail'];
		};
		/**
		 * @description What a re-run of the match did.
		 * @enum {string}
		 */
		MatchResult: 'applied' | 'needs_review' | 'failed' | 'no_providers';
		/**
		 * @description Where a work is in metadata matching.
		 * @enum {string}
		 */
		MatchState: 'unmatched' | 'auto_matched' | 'needs_review' | 'confirmed' | 'no_match';
		/** @description Which works to merge. */
		MergeRequest: {
			/** @description The works that go: their items move to `into` and they are deleted. At most 50. */
			from: number[];
			/**
			 * Format: int64
			 * @description The work that stays; it keeps its own metadata.
			 */
			into: number;
		};
		/**
		 * @description Finished reads in a period, by format. A read's format is its `format_hint`, else what the
		 *     book has (only audio: audiobook, only EPUB/PDF: ebook), else `unknown`.
		 */
		MonthCount: {
			/** Format: int64 */
			audiobook: number;
			/** Format: int64 */
			ebook: number;
			/**
			 * Format: int32
			 * @description 1 (January) to 12.
			 */
			month: number;
			/** Format: int64 */
			unknown: number;
		};
		/** @description What `POST /api/v1/collections/{id}/move` takes. */
		MoveRequest: {
			/**
			 * Format: int64
			 * @description The folder to move it into (one of yours, a normal folder, not itself or inside itself);
			 *     null for the top level.
			 */
			parent_id?: number | null;
		};
		/**
		 * @description The libraries you chose not to see. (What you may see is the admin's choice: these are only
		 *     the ones you unticked among them.)
		 */
		MyLibraries: {
			hidden_library_ids: number[];
		};
		/** @description What hiding or showing a page concerns. */
		PageChange: {
			/**
			 * Format: int32
			 * @description How many comics of the series (or of the book, without one) have the picture.
			 */
			comics: number;
			/**
			 * @description False: the page is not among the first or last five, where pictures are counted, so there
			 *     may be more.
			 */
			exact: boolean;
			/** @description The archive has no checksum for the page: only this page of this file is meant. */
			page_only: boolean;
		};
		/** @description One page of a comic. */
		PageInfo: {
			/** Format: int32 */
			height?: number | null;
			/**
			 * @description The readers skip this page: a person hid it (ADR 0039 slice 13). It keeps its number and
			 *     can still be fetched. Absent (also from older servers): false.
			 */
			hidden?: boolean;
			/**
			 * Format: int32
			 * @description The number to put in the page URL (0 is the first page).
			 */
			index: number;
			/** @description The name of the image inside the archive or folder. */
			name: string;
			/**
			 * Format: int32
			 * @description Pixels; null: not known without decoding the image.
			 */
			width?: number | null;
		};
		/** @description A page to show for a group, and what `.../hide` and `.../show` take. */
		PageRef: {
			/** Format: int32 */
			index: number;
			/** Format: int64 */
			item_id: number;
		};
		/** @description The pages of a comic in reading order. */
		PagesResponse: {
			/** Format: int32 */
			count: number;
			/**
			 * Format: int64
			 * @description `hidden_pages_revision` of `GET /api/v1/me/changes` when this list was made: a client that
			 *     keeps the list asks again when that number is another. Absent from older servers, which
			 *     cannot hide pages.
			 */
			hidden_revision?: number;
			pages: components['schemas']['PageInfo'][];
		};
		/** @description A review of a book read before the Journal, with when it was read. */
		PastReadRequest: {
			/** @description Plain text, at most 20000 characters. Default empty. */
			body?: string;
			format_hint?: components['schemas']['ReadFormat'] | null;
			/**
			 * Format: int32
			 * @description 1 to 12.
			 */
			month?: number | null;
			/**
			 * Format: int64
			 * @description 1 to 10 (half stars), or null. A review needs a rating or some text.
			 */
			rating_half_stars?: number | null;
			/**
			 * Format: int32
			 * @description When it was read: give `year` and `month`, or neither for "I don't remember".
			 */
			year?: number | null;
		};
		/** @description The read and the review that were written. */
		PastReadResponse: {
			read: components['schemas']['ReadInfo'];
			review: components['schemas']['ReviewInfo'];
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
			 *     book), "offset_s" (in that file), "total_s"}`. For a comic: `{"type": "comic", "page"
			 *     (1-based, 0 = not started), "pages" (the page count)}`; `percent` is `page / pages`.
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
			 * @description True when an admin changed what you may see at or after the `since` you sent: the answer is
			 *     then complete (as for `since=0`) and the client must drop all the progress it holds first,
			 *     because progress of books that became forbidden is not sent as a deletion.
			 */
			resync: boolean;
			/**
			 * Format: int64
			 * @description The server's clock when it answered, 5 seconds back (unix seconds): pass it as `since`
			 *     next time. The margin covers a write that was waiting for the database while this answer
			 *     was made, so no row is ever missed; rows from the margin come again, and that is harmless.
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
		 * @description Why a file is set aside (ADR 0017).
		 * @enum {string}
		 */
		QuarantineReason: 'crashed_scanner' | 'timed_out';
		/** @description A file that scans skip until an admin asks for another try. */
		QuarantinedFile: {
			/** Format: int64 */
			id: number;
			library: string;
			/** Format: int64 */
			library_id: number;
			/** @description The reason in words, for the Inbox. */
			message: string;
			/** @description The file (or folder of images), relative to the library folder. */
			path: string;
			reason: components['schemas']['QuarantineReason'];
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			since: number;
		};
		/** @description A book with your rating of it. */
		RatedBook: {
			/** Format: int64 */
			rating_half_stars: number;
			title: string;
			/** Format: int64 */
			work_id: number;
		};
		/** @description A read in the changes feed. */
		ReadChange: components['schemas']['ReadInfo'] & {
			/** @description True: it was deleted. */
			deleted: boolean;
		};
		/** @description A read and its work. */
		ReadEntry: {
			read: components['schemas']['ReadInfo'];
			work: components['schemas']['ReadWork'];
		};
		/**
		 * @description What a read was done with.
		 * @enum {string}
		 */
		ReadFormat: 'ebook' | 'audiobook';
		/** @description One time the signed-in user read, wants to read or dropped a work. */
		ReadInfo: {
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description Always sent; absent from older servers (means `day`). */
			date_precision?: components['schemas']['DatePrecision'];
			/** @description `YYYY-MM-DD`. Set when `status` is `finished`, unless `date_precision` is `unknown`. */
			finished_on?: string | null;
			format_hint?: components['schemas']['ReadFormat'] | null;
			/** Format: int64 */
			id: number;
			/** @description `YYYY-MM-DD`. */
			started_on?: string | null;
			status: components['schemas']['ReadStatus'];
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/** @description One page of the reading history. */
		ReadPage: {
			items: components['schemas']['ReadEntry'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many reads match in all, not only on this page.
			 */
			total: number;
		};
		/**
		 * @description Where a user is with a book.
		 * @enum {string}
		 */
		ReadStatus: 'want' | 'reading' | 'finished' | 'abandoned';
		/** @description The work a read is about, as the history shows it. */
		ReadWork: {
			/** @description Everyone credited (authors, narrators, translators), in credit order. */
			authors: components['schemas']['ContributorInfo'][];
			/** @description `/api/v1/works/{id}/cover` when the work has a cover, else null. */
			cover_url?: string | null;
			/** @description Genre slugs (ADR 0026), and the language code. */
			genres?: string[];
			/**
			 * @description The book's files are gone: it is in no catalogue and has no page (`GET /works/{id}` is
			 *     404). What you wrote about it stays. Absent from older servers (means false).
			 */
			gone?: boolean;
			/** Format: int64 */
			id: number;
			/**
			 * @description The formats of the book, as in the book list (`comic` among them: comics and manga); for
			 *     a gone book those its files were, if recorded.
			 */
			kinds?: components['schemas']['ItemKind'][];
			language?: string | null;
			series?: components['schemas']['SeriesRef'] | null;
			title: string;
		};
		/**
		 * @description The direction a comic is read in.
		 * @enum {string}
		 */
		ReadingDirection: 'ltr' | 'rtl' | 'webtoon';
		/** @description How many books you want to finish in a year. */
		ReadingGoal: {
			/**
			 * Format: int64
			 * @description Null: no goal.
			 */
			books?: number | null;
			/** Format: int32 */
			year: number;
		};
		/** @description What `PUT /api/v1/me/reading-goals/{year}` takes. */
		ReadingGoalRequest: {
			/**
			 * Format: int64
			 * @description 1 to 10000, or null to remove the goal.
			 */
			books?: number | null;
		};
		ReadingInfo: {
			/** Format: int64 */
			id: number;
			/** Format: int64 */
			item_id: number;
			/** Format: int64 */
			seconds: number;
			/** Format: int64 */
			started_at: number;
			/** Format: int64 */
			words?: number | null;
		};
		/** @description A chunk of reading time. */
		ReadingRequest: {
			/** @description Chosen by the client, at most 64 characters, as for listening. */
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
			/**
			 * Format: int64
			 * @description How many words the pages read in it had, 0 to 100,000; null where the text is not known
			 *     (comics).
			 */
			words?: number | null;
		};
		Recommendations: {
			/** @description In the order to show them. */
			items: components['schemas']['SimilarBook'][];
			status: components['schemas']['SimilarStatus'];
		};
		/** @description What `POST /api/v1/invite/redeem` takes. */
		RedeemInviteRequest: {
			code: string;
			/** @description Shown in the list of sessions. Web clients may leave it out. */
			device_name?: string | null;
			/** @description At least 8 characters. */
			password: string;
			/** @description Letters, digits and `. _ - @ +`, 1 to 64 characters. Unique, ignoring case. */
			username: string;
		};
		/** @description A picture that is in several comics of a series, or that was hidden in it. */
		RepeatedGroup: {
			/**
			 * Format: int32
			 * @description How many comics have it among their first or last five pages (a hidden one: at least 1).
			 */
			count: number;
			/**
			 * Format: int32
			 * @description CRC-32 and size of the picture; null for a single page without a checksum.
			 */
			crc?: number | null;
			hidden: boolean;
			/** @description Those comics, one page each, in reading order. */
			pages: components['schemas']['RepeatedPage'][];
			sample: components['schemas']['PageRef'];
			/** Format: int64 */
			size?: number | null;
		};
		/** @description One page of a group. */
		RepeatedPage: {
			/**
			 * Format: int32
			 * @description As in `GET /api/v1/items/{id}/pages`.
			 */
			index: number;
			/** Format: int64 */
			item_id: number;
			/** @description The title of the book. */
			label: string;
			/** Format: int64 */
			work_id: number;
		};
		RepeatedPages: {
			/** @description Hidden ones first, then by `count`. */
			groups: components['schemas']['RepeatedGroup'][];
		};
		/** @description What `POST /api/v1/users/{id}/password` takes. */
		ResetPasswordRequest: {
			/** @description The new password, at least 8 characters. */
			password: string;
			/** @description Also revoke the user's app passwords (OPDS, KOReader). Default false. */
			revoke_app_passwords?: boolean;
		};
		/** @description The book an entry was restored to. */
		RestoredEntry: {
			/** Format: int64 */
			item_id?: number | null;
			/**
			 * Format: int64
			 * @description Null when the item is not known any more: the scan that follows finds the files again.
			 */
			work_id?: number | null;
		};
		/**
		 * @description What the server still knows for sure after its database was restored from an older copy.
		 *
		 *     Until the client has taken over an answer with this, its writes may name books by ids that are
		 *     others' now. A client that sends the `server_time` it synced from last as the header
		 *     `moreader-synced` with every write is refused then: `412`, `restored`.
		 */
		RestoredInfo: {
			/**
			 * Format: int64
			 * @description Items up to this id are the same books as before. A higher id you hold may be another book's now.
			 */
			known_item: number;
			/**
			 * Format: int64
			 * @description Everything stored up to this time is there (unix seconds). What changed later may be lost.
			 */
			known_until: number;
			/**
			 * Format: int64
			 * @description The same for works.
			 */
			known_work: number;
		};
		/** @description A review in the changes feed. */
		ReviewChange: components['schemas']['ReviewInfo'] & {
			/** @description True: it was deleted. The other fields are then empty. */
			deleted: boolean;
		};
		/** @description The signed-in user's review of a work. */
		ReviewInfo: {
			/** @description Plain text (show it as text, never as HTML). May be empty. */
			body: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** @description Always true: reviews are private. Kept so that older clients can read the answer. */
			private: boolean;
			/**
			 * Format: int64
			 * @description 1 to 10 (half stars: 7 is 3.5 stars), or null for a review that is only text.
			 */
			rating_half_stars?: number | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			/** Format: int64 */
			work_id: number;
		};
		/** @description The new content of a review. It replaces the whole review: send everything you want to keep. */
		ReviewRequest: {
			/** @description Plain text, at most 20000 characters. Default empty. */
			body?: string;
			/** @description Ignored (reviews are always private). Accepted so that older clients can still send it. */
			private?: boolean;
			/**
			 * Format: int64
			 * @description 1 to 10 (half stars), or null. A review needs a rating or some text.
			 */
			rating_half_stars?: number | null;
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
			 * @description New items that joined an existing work (same ISBN or ASIN, or title and author).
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
		/** @description The numbers of one scope (the chosen year, or all time). */
		ScopeInfo: {
			/**
			 * Format: double
			 * @description Mean of your ratings in stars (0.5 to 5), null without ratings. For a year: the ratings
			 *     of the books you finished that year. For all time: every rating you gave.
			 */
			average_rating?: number | null;
			/** @description Your highest rated books of the scope, best first, at most 3. */
			best_rated: components['schemas']['RatedBook'][];
			/**
			 * Format: int64
			 * @description Finished reads (a re-read counts again).
			 */
			books_finished: number;
			/**
			 * Format: int64
			 * @description Different books among them.
			 */
			distinct_works: number;
			/** @description Books finished per genre, most first. */
			genres: components['schemas']['GenreBooks'][];
			/**
			 * Format: double
			 * @description Hours listened.
			 */
			hours_listened: number;
			/**
			 * Format: double
			 * @description Hours the readers timed (ADR 0039).
			 */
			hours_read: number;
			/**
			 * Format: int64
			 * @description Pages of the ebooks finished (the page count of the book's EPUB/PDF, where known).
			 */
			pages_read: number;
			/**
			 * Format: int64
			 * @description How many ratings the average and the distribution cover.
			 */
			rating_count: number;
			/** @description Ratings by half star: 10 numbers, the first counts half stars, the last five stars. */
			rating_distribution: number[];
			/** @description Up to 10 authors, most finished reads first. */
			top_authors: components['schemas']['TopAuthor'][];
		};
		/** @description What `POST /api/v1/files/{id}/send` takes. */
		SendRequest: {
			/**
			 * Format: int64
			 * @description One of your saved e-readers (`GET /api/v1/me/ereaders`). There is no other way to name a
			 *     recipient.
			 */
			ereader_id: number;
		};
		/** @description The answer of `POST /api/v1/files/{id}/send`. */
		SendResponse: {
			/** @description The name of the e-reader the mail went to. */
			sent_to: string;
		};
		/** @description A series with its works in reading order. */
		SeriesDetail: {
			/** @description The first age rating a work has. */
			age_rating?: string | null;
			/** @description The people credited as authors of its works (each once). */
			authors: components['schemas']['ContributorInfo'][];
			completeness?: components['schemas']['Completeness'] | null;
			cover_url?: string | null;
			/** Format: int64 */
			cover_work_id?: number | null;
			/** @description What the series is about, plain text, or null (comics, ADR 0029). */
			description?: string | null;
			/** Format: int64 */
			finished_count: number;
			/** @description The genres of its works, each once, in the order of the works. */
			genres: string[];
			/** Format: int64 */
			id: number;
			name: string;
			/**
			 * Format: int64
			 * @description The year it started, or null.
			 */
			published_year?: number | null;
			reading_direction?: components['schemas']['ReadingDirection'] | null;
			source?: components['schemas']['SourceInfo'] | null;
			tags: string[];
			/** Format: int64 */
			work_count: number;
			/** @description By volume, then chapter, then title; works with neither (specials) last. */
			works: components['schemas']['SeriesWork'][];
		};
		/** @description A series and the position in it. */
		SeriesEdit: {
			/**
			 * Format: double
			 * @description Position in the series (can be fractional, e.g. 2.5).
			 */
			index?: number | null;
			name: string;
		};
		/** @description One page of the list of series. */
		SeriesPage: {
			items: components['schemas']['SeriesSummary'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many series match in all, not only on this page.
			 */
			total: number;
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
		/**
		 * @description How a series stands as a whole.
		 * @enum {string}
		 */
		SeriesStatus: 'ongoing' | 'finished' | 'hiatus' | 'cancelled';
		/** @description A series as the grid shows it. */
		SeriesSummary: {
			/** @description `/api/v1/works/{id}/cover` of that work. */
			cover_url?: string | null;
			/**
			 * Format: int64
			 * @description The work whose cover stands for the series: the first one, in reading order, with a cover.
			 */
			cover_work_id?: number | null;
			/**
			 * Format: int64
			 * @description How many of its works you finished.
			 */
			finished_count: number;
			/** Format: int64 */
			id: number;
			/** @description The formats of its works, each once, whether or not they match. Absent from older servers. */
			kinds?: components['schemas']['ItemKind'][];
			/**
			 * Format: int64
			 * @description How many of them match `kind`, `filter` and `library_id` (all of them without any):
			 *     "3 of 7". Absent from older servers.
			 */
			matching_count?: number;
			name: string;
			/**
			 * Format: int64
			 * @description How many works the series has.
			 */
			work_count: number;
		};
		/**
		 * @description What `missing`, `have` count.
		 * @enum {string}
		 */
		SeriesUnit: 'volume' | 'chapter' | 'book';
		/** @description One work of a series. */
		SeriesWork: {
			/** Format: double */
			chapter_end?: number | null;
			/** Format: double */
			chapter_number?: number | null;
			cover_url?: string | null;
			/** @description Genre slugs (ADR 0026). */
			genres?: string[];
			/** @description You hid it (only listed with `include_hidden=true`). */
			hidden: boolean;
			/**
			 * Format: int64
			 * @description The work id.
			 */
			id: number;
			/**
			 * Format: int64
			 * @description The item to open in the reader: a comic that is on disk, else any item.
			 */
			item_id?: number | null;
			kinds: components['schemas']['ItemKind'][];
			/** @description Language code. */
			language?: string | null;
			/** @description None of its files is on disk now. */
			missing: boolean;
			my_read_status?: components['schemas']['ReadStatus'] | null;
			/**
			 * Format: double
			 * @description How far you got in it, 0 to 100; null if you never opened it.
			 */
			progress_percent?: number | null;
			/**
			 * Format: double
			 * @description Position in the series (the volume, else the chapter), if known.
			 */
			series_index?: number | null;
			subtitle?: string | null;
			title: string;
			/**
			 * Format: double
			 * @description The last volume and chapter of a file that holds a range. Absent from older servers.
			 */
			volume_end?: number | null;
			/** Format: double */
			volume_number?: number | null;
		};
		/** @description The answer of `POST /api/v1/series/works`. */
		SeriesWorkIds: {
			/** @description Series by series in the order asked, each in reading order. */
			ids: number[];
		};
		/** @description What `POST /api/v1/series/works` takes. */
		SeriesWorksRequest: {
			/** @description Also the works you hid. Default false. */
			include_hidden?: boolean;
			/** @description The series, at most 500. */
			series_ids: number[];
		};
		/** @description Basic facts about the running server. */
		ServerInfo: {
			/**
			 * @description The age ratings an admin can limit a user to (`PATCH /api/v1/users/{id}`), most
			 *     permissive first. Ratings with the same rank are equivalent.
			 */
			age_ratings: string[];
			/** @description What this server can do beyond the basics. */
			features: components['schemas']['Features'];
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
			/**
			 * @description The one-time code the server wrote to its log and to `<config>/setup-code.txt` when it
			 *     started without users. Case, spaces and dashes do not matter.
			 */
			setup_code: string;
			/** @description Letters, digits and `. _ - @ +`, 1 to 64 characters. */
			username: string;
		};
		/** @description One of your folders and how many of the matching books are in it. */
		ShelfCount: {
			/** Format: int64 */
			count: number;
			/** Format: int64 */
			id: number;
			/** @description As stored. With `parent_id`, clients can show the path of a folder inside another. */
			name: string;
			/** Format: int64 */
			parent_id?: number | null;
		};
		/** @description The answer of `POST /api/v1/me/hidden/remove`. */
		ShowResponse: {
			/**
			 * Format: int64
			 * @description How many are shown again (works that were not hidden do not count).
			 */
			shown: number;
		};
		/** @description What `POST /api/v1/users/{id}/sign-out` takes. */
		SignOutRequest: {
			/** @description Also revoke the user's app passwords (OPDS, KOReader). Default false. */
			revoke_app_passwords?: boolean;
		};
		/** @description What a password reset or a sign-out removed. */
		SignedOut: {
			/**
			 * Format: int64
			 * @description App passwords revoked.
			 */
			app_passwords: number;
			/**
			 * Format: int64
			 * @description Sessions signed out.
			 */
			sessions: number;
		};
		/** @description One suggestion: exactly one of `work` and `external` is set. */
		SimilarBook: {
			/** @description At most 2, strongest first; empty in `/similar`. */
			because: components['schemas']['Because'][];
			external?: components['schemas']['ExternalBook'] | null;
			work?: components['schemas']['WorkSummary'] | null;
		};
		SimilarBooks: {
			/** @description In the order to show them. */
			items: components['schemas']['SimilarBook'][];
			source: components['schemas']['SimilarSource'];
			status: components['schemas']['SimilarStatus'];
		};
		/**
		 * @description Where the similar books come from.
		 * @enum {string}
		 */
		SimilarSource: 'hardcover' | 'anilist' | 'library';
		/**
		 * @description Whether a list is still being fetched.
		 * @enum {string}
		 */
		SimilarStatus: 'ready' | 'pending';
		/** @description Where the metadata of a work or series comes from, to be credited (ADR 0029). */
		SourceInfo: {
			/** @description The name to show: `AniList`. */
			name: string;
			/** @description `anilist`. */
			provider: string;
			/** @description The https page of the entry there. */
			url: string;
		};
		/** @description The answer of `POST /api/v1/items/{id}/split`. */
		SplitResponse: {
			/**
			 * Format: int64
			 * @description The work the item came from.
			 */
			old_work_id: number;
			/**
			 * Format: int64
			 * @description The new work that now owns the item.
			 */
			work_id: number;
		};
		/** @description What to install. */
		StartDictionaryJob: {
			/** @description The language of the books (`en`). */
			lang: string;
			source: components['schemas']['DictionaryJobSource'];
			/** @description Keep translations into these languages (none: keep none). */
			targets?: string[];
		};
		/** @description Your reading statistics. Only `finished` reads count, in the year of their `finished_on`. */
		StatsInfo: {
			all_time: components['schemas']['ScopeInfo'];
			/** @description Years in which you finished something, ascending. */
			available_years: number[];
			/** @description The 12 months of `year`. */
			months: components['schemas']['MonthCount'][];
			/** @description The numbers for `year`. */
			selected: components['schemas']['ScopeInfo'];
			/**
			 * Format: int32
			 * @description The year `months` and `selected` are about.
			 */
			year: number;
			/** @description Every year from your first to your last finished read, also those with none. */
			years: components['schemas']['YearCount'][];
		};
		/** @description A tag and how many books have it. */
		TagCount: {
			/** Format: int64 */
			count: number;
			/** @description As the `tag` filter takes it (ASCII case ignored). */
			tag: string;
		};
		/** @description An author and how many of their books you finished. */
		TopAuthor: {
			/**
			 * Format: int64
			 * @description Finished reads of their books (a re-read counts again).
			 */
			books: number;
			/** Format: int64 */
			id: number;
			name: string;
		};
		TranslateRequest: {
			/** @description The language of the text (`en`), or `auto` to let LibreTranslate guess. */
			source: string;
			/** @description The language to translate into (`pt`). */
			target: string;
			/** @description 1 to 1000 characters. */
			text: string;
		};
		TranslateResponse: {
			/** @description What LibreTranslate took the language to be, when `source` was `auto`. */
			detected_source?: string | null;
			source: string;
			target: string;
			translation: string;
		};
		/** @description One format of a book in the trash. */
		TrashEntry: {
			/**
			 * @description The library allows it (`allow_delete`): it can be restored or deleted for good. While this
			 *     is false the entry stays, also past `expires_at`.
			 */
			can_change: boolean;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			deleted_at: number;
			/** @description The name of the admin who deleted it; null when that account is gone. */
			deleted_by?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds. After this it is deleted for good (once a day).
			 */
			expires_at: number;
			/** @description Empty when the files were missing already. */
			files: components['schemas']['TrashedFile'][];
			/** Format: int64 */
			id: number;
			kind?: components['schemas']['ItemKind'] | null;
			library: string;
			/** Format: int64 */
			library_id: number;
			/**
			 * Format: int64
			 * @description Bytes, all files together.
			 */
			size: number;
			/** @description The title of the book when it was deleted. */
			title: string;
		};
		/** @description What is in the trash, the last deleted first. */
		TrashList: {
			entries: components['schemas']['TrashEntry'][];
			/**
			 * Format: int64
			 * @description Bytes, all entries together.
			 */
			total_size: number;
		};
		/** @description A file in the trash. */
		TrashedFile: {
			/** @description Where it was, relative to the library folder, and where it goes back to. */
			path: string;
			/**
			 * Format: int64
			 * @description Bytes.
			 */
			size: number;
		};
		/**
		 * @description The language of the app.
		 * @enum {string}
		 */
		UiLanguage: 'system' | 'en' | 'pt-BR';
		/**
		 * @description A review of a book that has no read to carry it (a rating given before the Journal, or from
		 *     the book page). Show it under "Earlier"; `POST /api/v1/works/{id}/journal-review` gives it a
		 *     read.
		 */
		UnreadReview: {
			clipping_previews: components['schemas']['ClippingPreview'][];
			/** Format: int64 */
			clippings: number;
			matched_clipping?: components['schemas']['ClippingPreview'] | null;
			review: components['schemas']['ReviewInfo'];
			work: components['schemas']['ReadWork'];
		};
		/**
		 * @description What `PATCH /api/v1/annotations/{id}` takes. A field that is absent stays; `null` clears it
		 *     (a highlight always has a colour).
		 */
		UpdateAnnotationRequest: {
			color?: components['schemas']['AnnotationColor'] | null;
			note?: string | null;
		};
		/** @description What `PATCH /api/v1/bookmarks/{id}` takes. A field that is absent stays; `null` clears it. */
		UpdateBookmarkRequest: {
			color?: string | null;
			note?: string | null;
		};
		/** @description What `PATCH /api/v1/clippings/{id}` takes. A field that is absent stays. */
		UpdateClippingRequest: {
			/** @description `null` or empty clears it. */
			note?: string | null;
			/**
			 * Format: double
			 * @description Only for a moment.
			 */
			position_s?: number | null;
			rect?: components['schemas']['ClippingRect'] | null;
			/**
			 * Format: double
			 * @description Only for a moment.
			 */
			span_s?: number | null;
		};
		/**
		 * @description What `PATCH /api/v1/collections/{id}` takes. A field that is absent stays; `null` clears the
		 *     ones that can be empty.
		 */
		UpdateCollectionRequest: {
			/**
			 * Format: int64
			 * @description The cover: a work you can see; `null` removes it.
			 */
			cover_work_id?: number | null;
			description?: string | null;
			/** @description Replace a smart folder's filter. */
			filter?: Record<string, never> | null;
			name?: string | null;
			/** @description Turn the reading order on or off (positions are kept). */
			ordered?: boolean | null;
			/**
			 * Format: int64
			 * @description Its place among the folders next to it.
			 */
			position?: number | null;
			visibility?: components['schemas']['Visibility'] | null;
		};
		/** @description Fields that are left out stay as they are. */
		UpdateLibraryRequest: {
			/**
			 * @description Allow admins to delete books here. Turning it on is refused when the server cannot write
			 *     to the folder. While it is off nothing in the folder is changed, its trash included.
			 */
			allow_delete?: boolean | null;
			kind_hint?: components['schemas']['LibraryKind'] | null;
			/** @description Turn online metadata lookups for this library on or off. */
			metadata_lookups?: boolean | null;
			name?: string | null;
			/**
			 * @description The mount point moved: the books keep their (relative) paths and are found under the new
			 *     folder. Same rules as when creating.
			 */
			root?: string | null;
		};
		/** @description A change to a read. Fields left out stay as they are; null clears a date or the hint. */
		UpdateReadRequest: {
			date_precision?: components['schemas']['DatePrecision'] | null;
			finished_on?: string | null;
			format_hint?: components['schemas']['ReadFormat'] | null;
			/**
			 * @description Changing the status to `want` or `reading` drops the dates that status cannot have,
			 *     and `finished` without a `finished_on` sets today (UTC).
			 */
			started_on?: string | null;
			status?: components['schemas']['ReadStatus'] | null;
		};
		/** @description What `PATCH /api/v1/me/settings` takes: only the fields that are sent change. */
		UpdateSettingsRequest: {
			appearance?: components['schemas']['Appearance'] | null;
			/** @description The whole list, at most 64 language codes. */
			dictionaries?: string[] | null;
			/** @description Keep the words that are looked up. */
			keep_words?: boolean | null;
			library_filter?: components['schemas']['LibraryFilter'] | null;
			/** @description A works sort (`title`, `author`, `-added`, ...); `null` removes the default. */
			library_sort?: string | null;
			setup_done?: boolean | null;
			/** @description A language code (`pt`, `zh-yue`); `null` forgets the choice. */
			translation_target?: string | null;
			ui_language?: components['schemas']['UiLanguage'] | null;
		};
		/** @description What `PATCH /api/v1/users/{id}` takes: every field is optional and absent ones stay. */
		UpdateUserRequest: {
			/**
			 * @description Whether works with no age rating (none, or `Unknown` / `Rating Pending`) stay visible
			 *     while a limit is set. Works whose rating text cannot be read are never visible under a
			 *     limit. When this request sets a limit on a user who had none and `allow_unrated` is not
			 *     given, it is turned **off**; a value that is given always wins, and changing a limit that
			 *     exists keeps the current value.
			 */
			allow_unrated?: boolean | null;
			/** @description Whether the user may identify books (ADR 0022). Takes effect on their next request. */
			can_identify?: boolean | null;
			library_access?: components['schemas']['LibraryAccess'] | null;
			/** @description Replaces the user's list of libraries (ids of existing libraries). */
			library_ids?: number[] | null;
			/**
			 * @description The age limit; `null` removes it. One of the ratings listed by `GET /api/v1/info`
			 *     (`age_ratings`); case, spaces and common spellings (`18+`, `Mature (17+)`, `R18 +`) are
			 *     accepted and stored as the name on the scale.
			 */
			max_age_rating?: string | null;
			role?: components['schemas']['Role'] | null;
		};
		UpdateWordRequest: {
			known: boolean;
		};
		/** @description A user as admins see them. */
		UserDetail: {
			/** @description Works with no (or an unknown) age rating stay visible while a limit is set. */
			allow_unrated: boolean;
			/**
			 * @description May identify books (ADR 0022): search the metadata providers and apply a result to a
			 *     book they can see. On by default. Admins may whatever this says.
			 */
			can_identify: boolean;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			/** Format: int64 */
			id: number;
			/** @description `all`: every library. `some`: only `library_ids`. Admins always see everything. */
			library_access: components['schemas']['LibraryAccess'];
			/** @description The libraries a `some` user may use (kept when switching back to `all`). */
			library_ids: number[];
			/**
			 * @description The highest age rating the user may see (`Everyone`, `Teen`, `Mature 17+`, ... see
			 *     `GET /api/v1/info`), or null for no limit.
			 */
			max_age_rating?: string | null;
			role: components['schemas']['Role'];
			username: string;
		};
		/** @description The signed-in user. */
		UserInfo: {
			/**
			 * @description May search the metadata providers and apply a result to a book (ADR 0022): always true
			 *     for admins.
			 */
			can_identify: boolean;
			/** Format: int64 */
			id: number;
			role: components['schemas']['Role'];
			username: string;
		};
		/** @description What `POST /api/v1/filters/validate` takes: a filter as a JSON value (not text). */
		ValidateFilterRequest: {
			/** @description The filter, e.g. `{"all": [{"kind": "epub"}, {"author": "Le Guin"}]}`. */
			filter: Record<string, never>;
		};
		/** @description The answer of `POST /api/v1/filters/validate`. */
		ValidateFilterResponse: {
			/**
			 * Format: int64
			 * @description How many works match it right now, for you (only when valid).
			 */
			matches?: number | null;
			/** @description What is wrong, for a person. Null when valid. */
			message?: string | null;
			/** @description Where the first problem is, e.g. `all[2].kind` (empty for the top level or when valid). */
			path?: string | null;
			/** @description Is the filter good (and its references, such as folders, usable)? */
			valid: boolean;
		};
		/**
		 * @description Who can see a folder.
		 * @enum {string}
		 */
		Visibility: 'private' | 'shared';
		/** @description A voice model of the catalogue. */
		VoiceModel: {
			/** @description Why the last install failed. */
			error: string | null;
			installed: boolean;
			installing: boolean;
			/** @description The language it hears (`en`, `pt`). */
			language: string;
			licence: string;
			licence_url: string;
			name: string;
			/**
			 * Format: double
			 * @description 0 to 1 while installing.
			 */
			progress: number | null;
			/**
			 * Format: int64
			 * @description Bytes of the download.
			 */
			size: number;
			/** @description Where it comes from; the model card names its authors. */
			source_url: string;
		};
		/** @description A word you looked up. */
		WordInfo: {
			/**
			 * Format: int64
			 * @description How many times it was looked up.
			 */
			count: number;
			/** Format: int64 */
			created_at: number;
			/** @description A UUID. */
			id: string;
			/** Format: int64 */
			item_id?: number | null;
			known: boolean;
			/** @description A language tag (`en`, `pt-BR`). */
			language: string;
			/** @description The place in the item (a Readium Locator), with `item_id`. */
			locator?: Record<string, never> | null;
			/** @description The sentence it stood in, when known. */
			sentence?: string | null;
			/** Format: int64 */
			updated_at: number;
			word: string;
			/**
			 * Format: int64
			 * @description The book it was looked up in, while you may see it. `work_title` stays when the book goes.
			 */
			work_id?: number | null;
			work_title?: string | null;
		};
		/** @description The entries of one word of the selection. */
		WordLookup: {
			/** @description Empty: not in the dictionary. */
			entries: components['schemas']['DictionaryEntry'][];
			/** @description The word as selected, without the punctuation around it. */
			word: string;
		};
		WordPage: {
			items: components['schemas']['WordInfo'][];
			/** Format: int64 */
			limit: number;
			/** Format: int64 */
			offset: number;
			/**
			 * Format: int64
			 * @description How many words match, on all pages.
			 */
			total: number;
		};
		/** @description A work with everything the detail page needs. */
		WorkDetail: {
			/** @description Free text from ComicInfo, e.g. `Teen`. */
			age_rating?: string | null;
			asin?: string | null;
			authors: components['schemas']['ContributorInfo'][];
			/**
			 * @description May you identify this book (ADR 0022): search the providers, apply a candidate, mark it
			 *     as having no match? Use it to offer "Identify".
			 */
			can_identify: boolean;
			/** Format: double */
			chapter_end?: number | null;
			/**
			 * Format: double
			 * @description Comics: the chapter this work is (`c044.5` is 44.5), if it is one.
			 */
			chapter_number?: number | null;
			/** @description Your folders that contain it (`GET /api/v1/collections/{id}`), by name. */
			collections: components['schemas']['CollectionRef'][];
			cover_url?: string | null;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			created_at: number;
			description?: string | null;
			genres: string[];
			/** @description You hid it (ADR 0014). */
			hidden: boolean;
			/** Format: int64 */
			id: number;
			/**
			 * Format: int64
			 * @description When that was (unix seconds). Only admins are told.
			 */
			identified_at?: number | null;
			/**
			 * @description Who last applied a candidate to the work. Only admins are told; null for others, when
			 *     nobody did, and when that account was deleted since (`identified_at` is still set then).
			 */
			identified_by?: string | null;
			isbn?: string | null;
			items: components['schemas']['ItemInfo'][];
			/** @description Language code, e.g. `en`. */
			language?: string | null;
			/** @description The libraries holding the items above (only ones you may access), ascending. */
			library_ids: number[];
			/**
			 * @description The fields a person edited by hand (`title`, `subtitle`, `description`, `series`,
			 *     `language`, `isbn`, `asin`, `published_year`, `authors`, `narrators`, `cover`). Matching
			 *     metadata from the providers never changes them.
			 */
			locked_fields: string[];
			match_state?: components['schemas']['MatchState'] | null;
			/**
			 * Format: int64
			 * @description Your rating in half stars (1 to 10), if you gave one.
			 */
			my_rating_half_stars?: number | null;
			my_read_status?: components['schemas']['ReadStatus'] | null;
			/**
			 * Format: int64
			 * @description The year it was published, when known.
			 */
			published_year?: number | null;
			reading_direction?: components['schemas']['ReadingDirection'] | null;
			series?: components['schemas']['SeriesRef'] | null;
			source?: components['schemas']['SourceInfo'] | null;
			subtitle?: string | null;
			tags: string[];
			title: string;
			/**
			 * Format: int64
			 * @description Unix seconds.
			 */
			updated_at: number;
			/**
			 * Format: double
			 * @description The last volume and chapter of a file that holds a range (`v01-03`). Absent from older
			 *     servers.
			 */
			volume_end?: number | null;
			/**
			 * Format: double
			 * @description Comics: the volume this work is (`v03` is 3), if it is one.
			 */
			volume_number?: number | null;
		};
		/**
		 * @description What to change on a work. A field that is left out stays as it is; `null` clears the fields
		 *     that can be empty. Every field that is set becomes locked.
		 */
		WorkEdit: {
			/** @description Audible/Amazon ASIN (10 letters and digits). */
			asin?: string | null;
			/** @description All the authors, in order. Replaces the list; an empty list removes them. */
			authors?: string[] | null;
			/** @description Plain text. */
			description?: string | null;
			/** @description The genres, as slugs, at most 5. Replaces the list. */
			genres?: string[] | null;
			/** @description ISBN-10 or ISBN-13 (hyphens allowed); stored as ISBN-13. */
			isbn?: string | null;
			/** @description Language code such as `en` or `pt-br`. */
			language?: string | null;
			/** @description All the narrators, in order. */
			narrators?: string[] | null;
			/** Format: int64 */
			published_year?: number | null;
			reading_direction?: components['schemas']['ReadingDirection'] | null;
			series?: components['schemas']['SeriesEdit'] | null;
			subtitle?: string | null;
			/** @description The tags, at most 15 of 60 characters. Replaces the list. */
			tags?: string[] | null;
			/** @description 1 to 500 characters. */
			title?: string | null;
			/**
			 * @description Fields to unlock (hand back to metadata matching), from `title`, `subtitle`,
			 *     `description`, `series`, `language`, `isbn`, `asin`, `published_year`, `authors`,
			 *     `narrators`, `cover`, `genres`, `tags`,
			 *     `reading_direction` (which also drops the chosen value: the match and the file say it again). Wins over a lock caused by editing the same field in this request.
			 */
			unlock?: string[] | null;
		};
		/** @description A list of work ids (`POST .../works` and `PUT .../order`). */
		WorkIds: {
			/** @description At most 500. */
			work_ids: number[];
		};
		/** @description Where one work stands in metadata matching, with what a person needs to settle it. */
		WorkMatchInfo: {
			/**
			 * Format: double
			 * @description The score of the best candidate, if there is one.
			 */
			best_score?: number | null;
			/** @description The candidates stored by the last match (at most 5), best first. */
			candidates: components['schemas']['CandidateInfo'][];
			items: components['schemas']['MatchItem'][];
			/**
			 * @description Files of this book that no scan reads until an admin retries them. Admins only: empty for
			 *     others.
			 */
			quarantined: components['schemas']['QuarantinedFile'][];
			state?: components['schemas']['MatchState'] | null;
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
			/**
			 * Format: int64
			 * @description When it was added to the library, unix seconds (the `added` sort).
			 */
			added_at?: number;
			/**
			 * @description The first author's name as the `author` sort files it ("Miller, Madeline"); null without
			 *     an author.
			 */
			author_sort?: string | null;
			/** @description Everyone credited (authors, narrators, translators), in credit order. */
			authors: components['schemas']['ContributorInfo'][];
			/** Format: double */
			chapter_end?: number | null;
			/**
			 * Format: double
			 * @description Comics: the chapter this work is, if it is one.
			 */
			chapter_number?: number | null;
			/** @description `/api/v1/works/{id}/cover` when the work has a cover, else null. */
			cover_url?: string | null;
			/** @description Genre slugs (ADR 0026), as `genre` filters them. */
			genres?: string[];
			/** @description You hid it (ADR 0014). Hidden works are only listed with `include_hidden=true`. */
			hidden: boolean;
			/** Format: int64 */
			id: number;
			/** @description The formats this work is available in, without repeats. */
			kinds: components['schemas']['ItemKind'][];
			/** @description Language code, e.g. `en` or `pt-br`. */
			language?: string | null;
			/**
			 * Format: int64
			 * @description When you last read or listened to it, unix seconds (the `last_read` sort); null: never.
			 */
			last_read_at?: number | null;
			/**
			 * @description The libraries holding at least one item of this work that you may access, ascending. Never
			 *     lists a library you cannot use.
			 */
			library_ids: number[];
			/** @description True if none of its files is on disk now (they went missing or were never found). */
			missing: boolean;
			/**
			 * Format: int64
			 * @description Your rating in half stars (1 to 10), if you gave one.
			 */
			my_rating_half_stars?: number | null;
			my_read_status?: components['schemas']['ReadStatus'] | null;
			/**
			 * @description Its metadata waits for a person (`match_state` `needs_review`). Only those who may
			 *     identify books are told (ADR 0022): always false for other users.
			 */
			needs_review: boolean;
			/**
			 * Format: int64
			 * @description The year it was published (the `published` sort).
			 */
			published_year?: number | null;
			series?: components['schemas']['SeriesRef'] | null;
			subtitle?: string | null;
			title: string;
			/**
			 * Format: double
			 * @description The last volume and chapter of a file that holds a range (`v01-03`). Absent from older
			 *     servers.
			 */
			volume_end?: number | null;
			/**
			 * Format: double
			 * @description Comics: the volume this work is, if it is one.
			 */
			volume_number?: number | null;
		};
		/** @description Finished reads in a year, by format. */
		YearCount: {
			/** Format: int64 */
			audiobook: number;
			/** Format: int64 */
			ebook: number;
			/** Format: int64 */
			unknown: number;
			/** Format: int32 */
			year: number;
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
	delete_annotation: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Annotation id */
				id: string;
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such annotation of yours */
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
	update_annotation: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Annotation id */
				id: string;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateAnnotationRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['AnnotationInfo'];
				};
			};
			/** @description Note too long, or a highlight without a colour (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such annotation of yours */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Unknown colour (`invalid_request`) */
			422: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_app_passwords: {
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
					'application/json': components['schemas']['AppPasswordInfo'][];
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
	create_app_password: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateAppPasswordRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CreatedAppPassword'];
				};
			};
			/** @description Bad name (`invalid_name`) or too many app passwords (`too_many_app_passwords`) */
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
	delete_app_password: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description App password id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Revoked */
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
			/** @description No such app password among yours */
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
	sign_out_everywhere: {
		parameters: {
			query?: {
				/** @description Keep the session making this request. Default false: it is signed out too. */
				keep_current?: boolean;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Signed out; the cookie is cleared unless `keep_current` */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Malformed query */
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
	delete_bookmark: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Bookmark id */
				id: string;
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such bookmark of yours */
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
	update_bookmark: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Bookmark id */
				id: string;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateBookmarkRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['BookmarkInfo'];
				};
			};
			/** @description Text too long (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such bookmark of yours */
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
	get_candidate_cover: {
		parameters: {
			query: {
				work_id: number;
				provider: string;
				external_id: string;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The image */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'image/*': components['schemas']['Binary'];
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
			/** @description No such work (or you may not identify books), or an unknown candidate, no cover or it cannot be fetched (`no_cover`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too many covers fetched (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Matching is not set up (`metadata_unavailable`) */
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
	get_clipping: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Clipping id */
				id: string;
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
					'application/json': components['schemas']['ClippingEntry'];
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
			/** @description No such clipping of yours */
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
	delete_clipping: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Clipping id */
				id: string;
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such clipping of yours */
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
	update_clipping: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Clipping id */
				id: string;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateClippingRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ClippingInfo'];
				};
			};
			/** @description A field the kind does not have, or out of range (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such clipping of yours */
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
	list_collections: {
		parameters: {
			query?: {
				/**
				 * @description Only the folders inside this folder; `0` for the top level. Without it, every level (a
				 *     flat list you can turn into a tree with `parent_id`).
				 */
				parent_id?: number;
				/**
				 * @description `true`: only the folders other users shared with you. `false`: only yours. Without it:
				 *     yours, then the shared ones.
				 */
				shared?: boolean;
				/**
				 * @description Fill in `work_count`, `matching_count` and `finished_count` of every folder, smart ones
				 *     included. Implied by `kind`, `filter` and `library_id`.
				 */
				counts?: boolean;
				/** @description As on `GET /api/v1/works`, for `matching_count`. Every folder stays listed (0 = none). */
				kind?: components['schemas']['ItemKind'];
				/** @description As on `GET /api/v1/works` (JSON text), for `matching_count`. */
				filter?: string;
				/** @description As on `GET /api/v1/works`, for `matching_count`. */
				library_id?: number;
				/**
				 * @description With counts: count the works you hid too (default false, as the works list; note that
				 *     opening a normal folder shows its hidden works).
				 */
				include_hidden?: boolean;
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
					'application/json': components['schemas']['CollectionInfo'][];
				};
			};
			/** @description Bad query parameter (`invalid_request`) or filter (`invalid_filter`) */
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
	create_collection: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateCollectionRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CollectionInfo'];
				};
			};
			/** @description Bad name, parent, depth or filter (`invalid_request`, `invalid_filter`) */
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
			/** @description CSRF header missing (`csrf`) */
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
	get_collection: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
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
					'application/json': components['schemas']['CollectionInfo'];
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
			/** @description No such folder (or it is someone else's and not shared) */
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
	delete_collection: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder */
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
	update_collection: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateCollectionRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CollectionInfo'];
				};
			};
			/** @description Bad value (`invalid_request`, `invalid_filter`) */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder */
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
	move_collection: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['MoveRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CollectionInfo'];
				};
			};
			/** @description Into itself, into a smart folder, or more than 8 levels deep (`invalid_request`) */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder */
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
	set_collection_order: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['WorkIds'];
			};
		};
		responses: {
			/** @description Done */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not a reading list, or a work that is not in the folder (`invalid_request`) */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder */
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
	list_collection_works: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50). */
				limit?: number;
				/** @description How many works to skip (default 0). */
				offset?: number;
				/**
				 * @description `title`, `added`, `series`, `rating`, `last_read`, with `-` to reverse (see
				 *     `GET /api/v1/works`). A reading list is in its own order unless you give one.
				 */
				sort?: string;
				/**
				 * @description Smart folders only: also list the works you hid. (A normal folder always lists them,
				 *     marked `hidden`.)
				 */
				include_hidden?: boolean;
			};
			header?: never;
			path: {
				/** @description Folder id */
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
					'application/json': components['schemas']['WorkPage'];
				};
			};
			/** @description Bad query parameter (`invalid_request`, `invalid_sort`) */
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
			/** @description No such folder */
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
	add_collection_works: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['WorkIds'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['AddedWorks'];
				};
			};
			/** @description Too many works, or the folder is a smart folder (`invalid_request`) */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder or work */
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
	remove_collection_work: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Folder id */
				id: number;
				/** @description Work id */
				work_id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Removed */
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
			/** @description It is shared with you read-only (`read_only`) or CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such folder, or the work is not in it */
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
	list_continue: {
		parameters: {
			query?: {
				/** @description How many entries, 1 to 50 (default 12). */
				limit?: number;
				/** @description Also list the works you hid (marked `hidden`). Default false. */
				include_hidden?: boolean;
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
	list_dictionaries: {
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
					'application/json': components['schemas']['DictionaryInfo'][];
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
	delete_dictionary: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Language code */
				lang: string;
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin, or no dictionary for this language */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It is being built (`job_running`) */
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
	download_dictionary: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Language code */
				lang: string;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The database */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/vnd.sqlite3': components['schemas']['Binary'];
				};
			};
			/** @description Unchanged since `If-None-Match` */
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
			/** @description No dictionary for this language */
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
	lookup_dictionary: {
		parameters: {
			query: {
				/** @description The selection: at most 200 characters and 12 words. */
				q: string;
				/** @description Also give translations into this language (`pt`). */
				target?: string;
			};
			header?: never;
			path: {
				/** @description Language of the selection */
				lang: string;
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
					'application/json': components['schemas']['LookupResponse'];
				};
			};
			/** @description Empty or too long `q`, or a bad `target` (`invalid_request`) */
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
			/** @description No dictionary for this language */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Busy (`server_busy`) */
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
	get_dictionary_setup: {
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
					'application/json': components['schemas']['DictionarySetup'];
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
			/** @description Not an admin */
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
	start_dictionary_job: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['StartDictionaryJob'];
			};
		};
		responses: {
			202: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['DictionaryJob'];
				};
			};
			/** @description A bad code (`invalid_request`), a language that cannot be downloaded (`unsupported_language`), or no file on the server (`no_server_file`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description A job is running (`job_running`) */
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
	cancel_dictionary_job: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			202: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['DictionaryJob'];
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin, or no job is running */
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
	get_facets: {
		parameters: {
			query?: {
				/** @description As on `GET /api/v1/works`. */
				q?: string;
				/** @description As on `GET /api/v1/works`. */
				library_id?: number;
				/** @description As on `GET /api/v1/works`. */
				kind?: components['schemas']['ItemKind'];
				/**
				 * @description As on `GET /api/v1/works` (JSON text). To count the choices of one group (say genres),
				 *     leave that group's own condition out.
				 */
				filter?: string;
				/** @description As on `GET /api/v1/works`. Default false. */
				include_hidden?: boolean;
				/**
				 * @description `GET /api/v1/facets` only: name the tags that contain this (case, accents and punctuation
				 *     ignored), not only the most used.
				 */
				tag_q?: string;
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
					'application/json': components['schemas']['Facets'];
				};
			};
			/** @description Bad query parameter (`invalid_request`) or filter (`invalid_filter`) */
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
	send_file_to_ereader: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description File id (from `GET /api/v1/items/{id}/files`) */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['SendRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['SendResponse'];
				};
			};
			/** @description Not an EPUB, PDF, MOBI or AZW3 (`unsupported_format`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such file or e-reader of yours, the file is not on disk (`file_missing`), or the server cannot send mail (`send_disabled`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The file is bigger than `MOREADER_SEND_MAX_MB` (`too_large`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You sent too many today (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The mail server refused it (`send_failed`) */
			502: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	validate_filter: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ValidateFilterRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ValidateFilterResponse'];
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
	list_genres: {
		parameters: {
			query?: {
				/** @description As on `GET /api/v1/works`. */
				q?: string;
				/** @description As on `GET /api/v1/works`. */
				library_id?: number;
				/** @description As on `GET /api/v1/works`. */
				kind?: components['schemas']['ItemKind'];
				/**
				 * @description As on `GET /api/v1/works` (JSON text). To count the choices of one group (say genres),
				 *     leave that group's own condition out.
				 */
				filter?: string;
				/** @description As on `GET /api/v1/works`. Default false. */
				include_hidden?: boolean;
				/**
				 * @description `GET /api/v1/facets` only: name the tags that contain this (case, accents and punctuation
				 *     ignored), not only the most used.
				 */
				tag_q?: string;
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
					'application/json': components['schemas']['GenreList'];
				};
			};
			/** @description Bad query parameter (`invalid_request`) or filter (`invalid_filter`) */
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
	check_invite: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['InviteCodeRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['InviteCheckResponse'];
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
			/** @description Unknown, used, expired or revoked */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too many failed attempts from this address (`too_many_attempts`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	redeem_invite: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['RedeemInviteRequest'];
			};
		};
		responses: {
			/** @description The account was created and is signed in */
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
			/** @description Unknown, used, expired or revoked */
			404: {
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
			/** @description Too many failed attempts from this address (`too_many_attempts`); see `Retry-After` */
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
	list_invites: {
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
					'application/json': components['schemas']['InviteInfo'][];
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
			/** @description Not an admin */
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
	create_invite: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateInviteRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CreatedInvite'];
				};
			};
			/** @description Not 1, 7 or 30 days, an unknown age rating or library, or libraries without `some` (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin */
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
	revoke_invite: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Invite id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Revoked */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such invite, or not an admin */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description An account was already made with it (`invite_used`) */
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
	get_item_by_fingerprint: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Content fingerprint, `v2:...` (ADR 0004) */
				fingerprint: string;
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
					'application/json': components['schemas']['FingerprintMatch'];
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
			/** @description No such file */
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
	find_deleted_items: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['DeletedItemsRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['DeletedItems'];
				};
			};
			/** @description More than 500 ids (`invalid_items`) */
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
			/** @description CSRF header missing (`csrf`) */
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
	list_item_annotations: {
		parameters: {
			query?: {
				/** @description Only this kind. */
				kind?: components['schemas']['AnnotationKind'];
			};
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
					'application/json': components['schemas']['AnnotationInfo'][];
				};
			};
			/** @description Unknown kind (`invalid_request`) */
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
	create_item_annotation: {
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
				'application/json': components['schemas']['CreateAnnotationRequest'];
			};
		};
		responses: {
			/** @description You already had this id (or a bookmark on that comic page) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['AnnotationInfo'];
				};
			};
			/** @description Created */
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['AnnotationInfo'];
				};
			};
			/** @description A highlight of a comic or audiobook (`unsupported_item`); a bad locator, id or text, or 5000 annotations in this item already (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description The id belongs to something else (`conflict`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Unknown kind or colour (`invalid_request`) */
			422: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	list_item_bookmarks: {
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
					'application/json': components['schemas']['BookmarkInfo'][];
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
	create_item_bookmark: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id of a comic */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateBookmarkRequest'];
			};
		};
		responses: {
			/** @description You already had one on that page (or this id) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['BookmarkInfo'];
				};
			};
			/** @description Created */
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['BookmarkInfo'];
				};
			};
			/** @description The item is not a comic (`unsupported_item`), the page is outside 1..pages, the id or text is bad (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description The id belongs to something else (`conflict`) */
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
	create_clipping: {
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
				'application/json': components['schemas']['CreateClippingRequest'];
			};
		};
		responses: {
			/** @description You already had it (this id, or this highlight) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ClippingInfo'];
				};
			};
			/** @description Created */
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ClippingInfo'];
				};
			};
			/** @description A kind this format does not have (`unsupported_item`); missing, wrong or surplus fields (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description The id belongs to something else (`conflict`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Unknown kind (`invalid_request`) */
			422: {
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
	list_item_pages: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id of a comic */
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
					'application/json': components['schemas']['PagesResponse'];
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
			/** @description No such item, it is not a comic (`not_a_comic`), or its file is not on disk (`file_missing`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The archive cannot be read (`not_a_comic`) */
			422: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_item_page: {
		parameters: {
			query?: {
				/**
				 * @description Send the page scaled down to at most this many pixels wide (JPEG, 1 to 4096). A page that is
				 *     not wider is sent as the original image, unless that has more than 1 MB and a JPEG of the
				 *     same size is much smaller. Without `width`, or when the page is too large to scale within
				 *     the server's memory budget (about 24 megapixels), it is always the original.
				 */
				width?: number;
				/** @description What OPDS-PSE clients call `width`. */
				maxWidth?: number;
			};
			header?: never;
			path: {
				/** @description Item id of a comic */
				id: number;
				/** @description Page number from `GET /api/v1/items/{id}/pages`, 0 is the first */
				index: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The image: the original (`image/jpeg`, `image/png`, `image/webp`, `image/avif` or `image/gif`), or a JPEG made for `width` */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'image/*': components['schemas']['Binary'];
				};
			};
			/** @description Unchanged since `If-None-Match` */
			304: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Bad `width` (`invalid_request`) */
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
			/** @description No such item or page (`no_such_page`), not a comic (`not_a_comic`), or the file is not on disk (`file_missing`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The archive cannot be read, or the page is over 32 MiB (`not_a_comic`), or a 7z or RAR comic unpacks to more than the page cache may hold (`comic_too_large`) */
			422: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Another 7z or RAR comic is being unpacked (`server_busy`): try again after `Retry-After` seconds */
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
	hide_item_page: {
		parameters: {
			query?: {
				/** @description Only say what it would concern. Default false. */
				dry_run?: boolean;
			};
			header?: never;
			path: {
				/** @description Item id of a comic */
				id: number;
				/** @description Page number, 0 is the first */
				index: number;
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
					'application/json': components['schemas']['PageChange'];
				};
			};
			/** @description The first page is the cover and is never hidden (`cover_page`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item or page, not a comic, or you may not identify books */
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
	show_item_page: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Item id of a comic */
				id: number;
				/** @description Page number, 0 is the first */
				index: number;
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
					'application/json': components['schemas']['PageChange'];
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such item or page, not a comic, or you may not identify books */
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
	add_reading: {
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
				'application/json': components['schemas']['ReadingRequest'];
			};
		};
		responses: {
			/** @description Already stored (same `client_id`) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReadingInfo'];
				};
			};
			/** @description Stored */
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReadingInfo'];
				};
			};
			/** @description `seconds`, `words`, `started_at` or `client_id` out of bounds (`invalid_request`) */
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
	split_item: {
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
					'application/json': components['schemas']['SplitResponse'];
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
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It is the only item of its work (`only_item`) */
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
	list_koreader_progress: {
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
					'application/json': components['schemas']['KoreaderProgress'][];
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
	list_library_summaries: {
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
					'application/json': components['schemas']['LibrarySummary'][];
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
			/** @description The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`), or deleting cannot be allowed because the folder cannot be written to (`library_not_writable`, `library_unavailable`) */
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
			query?: {
				/** @description Read every file again, not only the new and changed ones. */
				full?: boolean;
			};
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
	list_library: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50; larger values are lowered to 200). */
				limit?: number;
				/** @description How many works to skip (default 0). */
				offset?: number;
				/**
				 * @description Search: every word must appear in the title, subtitle or a credited person's name,
				 *     ignoring case (letters beyond ASCII are case-folded in names only). Of more than 16
				 *     different words the longest count.
				 */
				q?: string;
				/** @description Only works that have an item in this library. */
				library_id?: number;
				/** @description Only works that have an item in this format. */
				kind?: components['schemas']['ItemKind'];
				/**
				 * @description A filter, as JSON text (URL-encoded): `{"all": [{"kind": "epub"}, {"author": "Le Guin"}]}`.
				 *     See `POST /api/v1/filters/validate` for the fields; a bad filter is a 400
				 *     (`invalid_filter`) that says where it is wrong.
				 */
				filter?: string;
				/**
				 * @description `title` (default), `author` (first author), `added` (newest first), `published` (newest
				 *     year first), `series`, `rating` (yours, best first) or `last_read` (yours, latest first);
				 *     a `-` in front reverses it (`-title`). Works without the value come last either way, ties
				 *     are by title; case and accents do not matter. `GET /api/v1/library` also takes `shelf`
				 *     (`-shelf`): the order of the one folder in the filter.
				 */
				sort?: string;
				/** @description Also list the works you hid (marked `hidden`). Default false. */
				include_hidden?: boolean;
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
					'application/json': components['schemas']['LibraryPage'];
				};
			};
			/** @description Bad query parameter (`invalid_request`, `invalid_sort`) */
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
	list_library_ids: {
		parameters: {
			query?: {
				/** @description As on `GET /api/v1/works`. */
				q?: string;
				/** @description As on `GET /api/v1/works`. */
				library_id?: number;
				/** @description As on `GET /api/v1/works`. */
				kind?: components['schemas']['ItemKind'];
				/** @description As on `GET /api/v1/works`. */
				filter?: string;
				/** @description As on `GET /api/v1/works`. */
				sort?: string;
				/** @description As on `GET /api/v1/works`. */
				include_hidden?: boolean;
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
					'application/json': components['schemas']['IdList'];
				};
			};
			/** @description Bad query parameter (`invalid_request`, `invalid_sort`) */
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
	get_my_activity: {
		parameters: {
			query?: {
				/** @description The year for the monthly numbers (default: the current year in your time zone). */
				year?: number;
				/**
				 * @description Your time zone, in minutes east of UTC (UTC+2 is `120`, UTC-3 is `-180`; the browser's
				 *     `-new Date().getTimezoneOffset()`), from -840 to 840. Hours listened in a year are counted
				 *     from your local midnights instead of UTC ones. Default 0 (UTC).
				 */
				tz_offset_minutes?: number;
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
					'application/json': components['schemas']['ActivityInfo'];
				};
			};
			/** @description Bad year or `tz_offset_minutes` (`invalid_request`) */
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
	list_my_annotations: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 500 (default 100). */
				limit?: number;
				/** @description How many to skip (default 0). */
				offset?: number;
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
					'application/json': components['schemas']['AnnotationPage'];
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
	get_my_changes: {
		parameters: {
			query?: {
				/** @description Unix seconds; changes at or after it are returned (default 0: everything). */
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
					'application/json': components['schemas']['ChangesInfo'];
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
	list_my_clippings: {
		parameters: {
			query?: {
				/** @description Only this kind. */
				kind?: components['schemas']['ClippingKind'];
				/** @description Only this book. */
				work_id?: number;
				/** @description Search the quotes and notes (case and accents do not matter). */
				q?: string;
				/** @description Page size, 1 to 500 (default 100). */
				limit?: number;
				/** @description How many to skip (default 0). */
				offset?: number;
				/** @description `newest` (default) or `book`. */
				sort?: components['schemas']['ClippingOrder'];
				/**
				 * @description A clipping id (from a link): answer with the page that has it (`offset` says where it
				 *     starts). `offset` is then used only if the filters leave the clipping out.
				 */
				clipping?: string;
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
					'application/json': components['schemas']['ClippingPage'];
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
	list_ereaders: {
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
					'application/json': components['schemas']['EreaderInfo'][];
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
	create_ereader: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateEreaderRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['EreaderInfo'];
				};
			};
			/** @description Bad name or address, or you have 10 already (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You saved this address already (`conflict`) */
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
	delete_ereader: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description E-reader id */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such e-reader of yours */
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
	list_my_fonts: {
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
					'application/json': components['schemas']['FontInfo'][];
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
	upload_my_font: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'multipart/form-data': components['schemas']['FontUpload'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['FontInfo'];
				};
			};
			/** @description No `file` part (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You have 10 fonts (`too_many_fonts`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description More than 5 MiB (`font_too_large`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not a TTF, OTF or WOFF2 font (`unsupported_font`) */
			415: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	delete_my_font: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Font id */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such font */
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
	get_my_font_file: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Font id */
				id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The font (`font/ttf`, `font/otf` or `font/woff2`) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'font/woff2': components['schemas']['Binary'];
				};
			};
			/** @description You have it (`If-None-Match`) */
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
			/** @description No such font */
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
	list_hidden_works: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50). */
				limit?: number;
				/** @description How many works to skip (default 0). */
				offset?: number;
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
	hide_works: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['HideRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['HideResponse'];
				};
			};
			/** @description Too many works (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description A work does not exist or you cannot see it */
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
	unhide_works: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['HideRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ShowResponse'];
				};
			};
			/** @description Too many works (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description A work does not exist or you cannot see it */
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
	unhide_work: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				work_id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description It is shown again */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You had not hidden it */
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
	list_imports: {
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
					'application/json': components['schemas']['ImportInfo'][];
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
	create_import: {
		parameters: {
			query?: {
				/** @description Stars and review texts. */
				reviews?: boolean;
				/** @description Shelves (tags), as folders of the books that are in the library. */
				shelves?: boolean;
				/** @description The want-to-read list. */
				to_read?: boolean;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** @description The export of Goodreads or StoryGraph, at most 10 MB and 20,000 lines */
		requestBody: {
			content: {
				'text/csv': string;
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ImportResult'];
				};
			};
			/** @description Not such an export (`unknown_format`) or too many lines (`too_many_lines`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Another import of yours is running (`import_running`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Bigger than 10 MB (`import_too_large`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too often (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	preview_import: {
		parameters: {
			query?: {
				/** @description Stars and review texts. */
				reviews?: boolean;
				/** @description Shelves (tags), as folders of the books that are in the library. */
				shelves?: boolean;
				/** @description The want-to-read list. */
				to_read?: boolean;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		/** @description The export of Goodreads or StoryGraph, at most 10 MB and 20,000 lines */
		requestBody: {
			content: {
				'text/csv': string;
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ImportPreview'];
				};
			};
			/** @description Not such an export (`unknown_format`) or too many lines (`too_many_lines`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Another import of yours is running (`import_running`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Bigger than 10 MB (`import_too_large`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too often (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	undo_import: {
		parameters: {
			query?: never;
			header?: never;
			path: {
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
					'application/json': components['schemas']['ImportUndone'];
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such import of yours, or taken back already */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Older than 30 days (`too_late`) */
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
	get_my_journal: {
		parameters: {
			query?: {
				/** @description Only reads of this year. */
				year?: number;
				/** @description Only `finished` or only `abandoned`. */
				status?: components['schemas']['ReadStatus'];
				/** @description Only entries that carry a review with text. */
				has_review?: boolean;
				/** @description Search titles, authors, reviews, quotes and notes (case and accents do not matter). */
				q?: string;
				/** @description Page size, 1 to 500 (default 50). */
				limit?: number;
				/** @description How many to skip (default 0). */
				offset?: number;
				/**
				 * @description Also put the books with clippings and no read in the timeline (`clipped`). They are
				 *     then left out of `reviews_without_read`. Default false (older clients).
				 */
				include_clipped?: boolean;
				/**
				 * @description A read id (from a link): answer with the page that has it. `offset` is then used only if
				 *     the filters leave the read out.
				 */
				read?: number;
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
					'application/json': components['schemas']['JournalPage'];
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
			/** @description `read` is not a read of yours */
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
	export_my_journal: {
		parameters: {
			query?: {
				/** @description Only the books with a read in this year. Default: everything. */
				year?: number;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description A UTF-8 Markdown document, as an attachment */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'text/markdown': string;
				};
			};
			/** @description Bad year (`invalid_request`) */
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
	get_my_journal_summary: {
		parameters: {
			query?: {
				/** @description Default: the current year in your time zone. */
				year?: number;
				/**
				 * @description Your time zone in minutes east of UTC, from -840 to 840 (default 0), as in
				 *     `GET /api/v1/me/stats`.
				 */
				tz_offset_minutes?: number;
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
					'application/json': components['schemas']['JournalSummary'];
				};
			};
			/** @description Bad year or `tz_offset_minutes` (`invalid_request`) */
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
	get_my_libraries: {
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
					'application/json': components['schemas']['MyLibraries'];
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
	set_my_libraries: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['MyLibraries'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['MyLibraries'];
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description A library does not exist or you may not use it */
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
	get_reading_goal: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Year */
				year: number;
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
					'application/json': components['schemas']['ReadingGoal'];
				};
			};
			/** @description Bad year (`invalid_request`) */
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
	put_reading_goal: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Year */
				year: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ReadingGoalRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReadingGoal'];
				};
			};
			/** @description Bad year or number (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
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
	list_my_reads: {
		parameters: {
			query?: {
				/** @description Only reads with this status. */
				status?: components['schemas']['ReadStatus'];
				/** @description Only reads of this year: the year they ended, else started, else were added. */
				year?: number;
				/** @description Page size, 1 to 1000 (default 200). */
				limit?: number;
				/** @description How many reads to skip (default 0). */
				offset?: number;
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
					'application/json': components['schemas']['ReadPage'];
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
	get_recommendations: {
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
					'application/json': components['schemas']['Recommendations'];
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
	get_my_settings: {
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
					'application/json': components['schemas']['AccountSettings'];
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
	update_my_settings: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateSettingsRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['AccountSettings'];
				};
			};
			/** @description A bad language code or too many dictionaries (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Unknown language or appearance (`invalid_request`) */
			422: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	get_my_stats: {
		parameters: {
			query?: {
				/** @description The year for the monthly numbers (default: the current year in your time zone). */
				year?: number;
				/**
				 * @description Your time zone, in minutes east of UTC (UTC+2 is `120`, UTC-3 is `-180`; the browser's
				 *     `-new Date().getTimezoneOffset()`), from -840 to 840. Hours listened in a year are counted
				 *     from your local midnights instead of UTC ones. Default 0 (UTC).
				 */
				tz_offset_minutes?: number;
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
					'application/json': components['schemas']['StatsInfo'];
				};
			};
			/** @description Bad year or `tz_offset_minutes` (`invalid_request`) */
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
	list_my_words: {
		parameters: {
			query?: {
				/** @description Text to find in the word, its sentence or the book's title. */
				q?: string;
				/** @description Only the words marked as known, or only the others. */
				known?: boolean;
				/** @description 1 to 500, default 100. */
				limit?: number;
				offset?: number;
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
					'application/json': components['schemas']['WordPage'];
				};
			};
			/** @description A bad `limit`, `offset` or `q` (`invalid_request`) */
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
	save_my_word: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateWordRequest'];
			};
		};
		responses: {
			/** @description You had it (or this `id` was sent before) */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WordInfo'];
				};
			};
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WordInfo'];
				};
			};
			/** @description An empty or too long word or sentence, or a bad language, id or locator (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description You keep 20,000 words already (`too_many_words`) */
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
	export_my_words: {
		parameters: {
			query: {
				/** @description `csv` or `anki` (tab separated text that Anki imports). */
				format: string;
			};
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description An attachment */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'text/csv': string;
				};
			};
			/** @description An unknown format (`invalid_request`) */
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
	delete_my_word: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Word id */
				id: string;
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such word */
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
	update_my_word: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Word id */
				id: string;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateWordRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WordInfo'];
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such word */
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
				 *     `server_time` of the previous answer. Rows stored in the last few seconds before it are
				 *     sent again: merge by `updated_at`.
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
	list_quarantined: {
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
					'application/json': components['schemas']['QuarantinedFile'][];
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
	retry_quarantined_file: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Id of the entry, from the Inbox */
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
			/** @description No such entry */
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
	delete_read: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Read id */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such read of yours */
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
	update_read: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Read id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateReadRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReadInfo'];
				};
			};
			/** @description Invalid dates or status */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such read of yours */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It would be a second open read of the work (`open_read_exists`) */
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
	list_series: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50). */
				limit?: number;
				/** @description How many series to skip (default 0). */
				offset?: number;
				/** @description Every word must appear in the name of the series, ignoring case. */
				q?: string;
				/** @description Only series with a work that has an item in this library. */
				library_id?: number;
				/** @description Count the works you hid too (a series whose works are all hidden is listed only then). */
				include_hidden?: boolean;
				/**
				 * @description As on `GET /api/v1/works`: only series with a work in this format are listed, and
				 *     `matching_count` counts those works.
				 */
				kind?: components['schemas']['ItemKind'];
				/** @description As on `GET /api/v1/works` (JSON text): only series with a matching work are listed. */
				filter?: string;
				/**
				 * @description `name` (default), `added` (a book added last first) or `last_read` (yours, latest first);
				 *     a `-` in front reverses it.
				 */
				sort?: string;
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
					'application/json': components['schemas']['SeriesPage'];
				};
			};
			/** @description Bad query parameter (`invalid_request`) or filter (`invalid_filter`) */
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
	list_series_ids: {
		parameters: {
			query?: {
				/** @description As on `GET /api/v1/series`. */
				q?: string;
				/** @description As on `GET /api/v1/series`. */
				library_id?: number;
				/** @description As on `GET /api/v1/series`. */
				include_hidden?: boolean;
				/** @description As on `GET /api/v1/series`. */
				kind?: components['schemas']['ItemKind'];
				/** @description As on `GET /api/v1/series`. */
				filter?: string;
				/** @description As on `GET /api/v1/series`. */
				sort?: string;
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
					'application/json': components['schemas']['IdList'];
				};
			};
			/** @description Bad query parameter (`invalid_request`) or filter (`invalid_filter`) */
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
	list_series_work_ids: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['SeriesWorksRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['SeriesWorkIds'];
				};
			};
			/** @description Too many series (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description A series does not exist or you cannot see it */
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
	get_series: {
		parameters: {
			query?: {
				/** @description Also list the works you hid (marked `hidden`). Default false. */
				include_hidden?: boolean;
			};
			header?: never;
			path: {
				/** @description Series id */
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
					'application/json': components['schemas']['SeriesDetail'];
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
			/** @description No such series */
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
	list_series_clippings: {
		parameters: {
			query?: {
				/** @description Only this kind. */
				kind?: components['schemas']['ClippingKind'];
				/** @description Search the quotes and notes (case and accents do not matter). */
				q?: string;
				/** @description Page size, 1 to 500 (default 100). */
				limit?: number;
				/** @description How many to skip (default 0). */
				offset?: number;
				/**
				 * @description A clipping id (from a link): answer with the page that has it (`offset` says where it
				 *     starts). `offset` is then used only if the filters leave the clipping out.
				 */
				clipping?: string;
			};
			header?: never;
			path: {
				/** @description Series id */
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
					'application/json': components['schemas']['ClippingPage'];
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
			/** @description No such series */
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
	get_repeated_pages: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Series id */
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
					'application/json': components['schemas']['RepeatedPages'];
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
			/** @description No such series, or you may not identify books */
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
	get_similar_to_series: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Series id */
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
					'application/json': components['schemas']['SimilarBooks'];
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
			/** @description No such series */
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
			/** @description Wrong setup code (`wrong_setup_code`), or the server has none until it is restarted (`setup_unavailable`) */
			403: {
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
			/** @description Too many wrong codes from this address (`too_many_attempts`); see `Retry-After` */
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
	translate_text: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['TranslateRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['TranslateResponse'];
				};
			};
			/** @description Empty or too long text or a bad language code (`invalid_request`), or a language the translator does not have (`unsupported_language`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Translation is not set up (`translate_disabled`; `GET /api/v1/info` says `features.translate: false`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description The request body is too large (`invalid_request`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description More than 60 in a minute (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description LibreTranslate cannot be reached (`translator_unavailable`) or did not answer properly (`translate_failed`) */
			502: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Busy (`server_busy`, `translator_busy`); see `Retry-After` */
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
	list_trash: {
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
					'application/json': components['schemas']['TrashList'];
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
	delete_items: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['DeleteItemsRequest'];
			};
		};
		responses: {
			/** @description The new entries of the trash */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['TrashList'];
				};
			};
			/** @description No items, or more than 100 (`invalid_items`) */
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
			/** @description No such item */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Nothing was deleted: the library does not allow it (`delete_not_allowed`) or cannot be written (`library_not_writable`, `library_unavailable`, `other_filesystem`, `unsafe_path`), a file is not what the last scan saw (`file_missing`, `file_changed`), it is a comic made of a folder of images (`is_a_folder`), or a scan is running (`scan_running`) */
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
	empty_trash: {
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
					'application/json': components['schemas']['EmptiedTrash'];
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
			/** @description A scan is running (`scan_running`) */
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
	delete_trash_entry: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Id of the entry */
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
			/** @description No such entry */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It could not be deleted: a part of the book is still in the library after a deletion that stopped half way (`partly_in_library`: restore it), or see `POST /api/v1/trash` */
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
	restore_trash_entry: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Id of the entry */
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
					'application/json': components['schemas']['RestoredEntry'];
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
			/** @description No such entry */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Nothing was changed: another file is in its place (`path_taken`), its files are not in the trash any more (`trash_files_gone`), or see `POST /api/v1/trash` */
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
	update_user: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description User id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['UpdateUserRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['UserDetail'];
				};
			};
			/** @description Unknown age rating, a library that does not exist or too many ids (`invalid_request`) */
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
			/** @description No such user */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It would leave no admin (`last_admin`) */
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
	reset_user_password: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description User id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ResetPasswordRequest'];
			};
		};
		responses: {
			/** @description The password was set */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['SignedOut'];
				};
			};
			/** @description The password is too short or too long */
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
			/** @description No such user */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description It is you (`cannot_reset_self`) */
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
	sign_out_user: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description User id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['SignOutRequest'];
			};
		};
		responses: {
			/** @description Signed out */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['SignedOut'];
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
			/** @description It is you (`cannot_sign_out_self`) */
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
	list_voice_models: {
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
					'application/json': components['schemas']['VoiceModel'][];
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
	install_voice_model: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Language code of a model in the list */
				language: string;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Being installed (or it is there already) */
			202: {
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
			/** @description Not an admin (`admin_required`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such model */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Another install is running (`install_running`) */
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
	remove_voice_model: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Language code of a model in the list */
				language: string;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description Removed, or the install stopped */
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
			/** @description Not an admin (`admin_required`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such model */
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
	list_works: {
		parameters: {
			query?: {
				/** @description Page size, 1 to 200 (default 50; larger values are lowered to 200). */
				limit?: number;
				/** @description How many works to skip (default 0). */
				offset?: number;
				/**
				 * @description Search: every word must appear in the title, subtitle or a credited person's name,
				 *     ignoring case (letters beyond ASCII are case-folded in names only). Of more than 16
				 *     different words the longest count.
				 */
				q?: string;
				/** @description Only works that have an item in this library. */
				library_id?: number;
				/** @description Only works that have an item in this format. */
				kind?: components['schemas']['ItemKind'];
				/**
				 * @description A filter, as JSON text (URL-encoded): `{"all": [{"kind": "epub"}, {"author": "Le Guin"}]}`.
				 *     See `POST /api/v1/filters/validate` for the fields; a bad filter is a 400
				 *     (`invalid_filter`) that says where it is wrong.
				 */
				filter?: string;
				/**
				 * @description `title` (default), `author` (first author), `added` (newest first), `published` (newest
				 *     year first), `series`, `rating` (yours, best first) or `last_read` (yours, latest first);
				 *     a `-` in front reverses it (`-title`). Works without the value come last either way, ties
				 *     are by title; case and accents do not matter. `GET /api/v1/library` also takes `shelf`
				 *     (`-shelf`): the order of the one folder in the filter.
				 */
				sort?: string;
				/** @description Also list the works you hid (marked `hidden`). Default false. */
				include_hidden?: boolean;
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
	list_duplicate_works: {
		parameters: {
			query?: {
				/** @description Groups per page (default 20, at most 100). */
				limit?: number;
				offset?: number;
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
					'application/json': components['schemas']['DuplicatePage'];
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
			/** @description Not an admin */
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
	set_works_different: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['DifferentRequest'];
			};
		};
		responses: {
			/** @description Remembered */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Not one list of 2 to 100 ids (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not an admin, or no such work or item */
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
	list_work_ids: {
		parameters: {
			query?: {
				/** @description As on `GET /api/v1/works`. */
				q?: string;
				/** @description As on `GET /api/v1/works`. */
				library_id?: number;
				/** @description As on `GET /api/v1/works`. */
				kind?: components['schemas']['ItemKind'];
				/** @description As on `GET /api/v1/works`. */
				filter?: string;
				/** @description As on `GET /api/v1/works`. */
				sort?: string;
				/** @description As on `GET /api/v1/works`. */
				include_hidden?: boolean;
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
					'application/json': components['schemas']['IdList'];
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
	link_duplicate_works: {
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
					'application/json': components['schemas']['LinkDuplicatesResponse'];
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
			/** @description A scan or another merge of duplicates is running (`scan_running`) */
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
	merge_works: {
		parameters: {
			query?: never;
			header?: never;
			path?: never;
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['MergeRequest'];
			};
		};
		responses: {
			/** @description The merged work */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WorkDetail'];
				};
			};
			/** @description `from` is empty, too long or contains `into` (`invalid_request`) */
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
			/** @description A work does not exist */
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
	edit_work: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['WorkEdit'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WorkDetail'];
				};
			};
			/** @description A value is not valid (`invalid_request`, `invalid_isbn`, `invalid_asin`) */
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
			/** @description No such work, or one you cannot see */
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
	alignment: {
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
					'application/json': components['schemas']['AlignmentStatus'];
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
	start_alignment: {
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
			/** @description Queued (or it is queued or running already) */
			202: {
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
			/** @description Not an admin (`admin_required`) */
			403: {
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
			/** @description The voice model is not installed (`no_model`), or nothing can be done (`no_pair`, `language`) */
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
	remove_alignment: {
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
			/** @description Stopped or removed */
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
			/** @description Not an admin (`admin_required`) */
			403: {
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
	accept_alignment: {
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
			/** @description In use */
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
			/** @description Not an admin (`admin_required`) */
			403: {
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
			/** @description There is no doubtful alignment (`not_doubtful`) */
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
	export_work_annotations: {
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
			/** @description A UTF-8 Markdown document, as an attachment */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'text/markdown': string;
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
	apply_candidate: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ApplyRequest'];
			};
		};
		responses: {
			/** @description The work as it is now */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such work (or you may not identify books), or the candidate is not known any more (`candidate_gone`: search again) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Online lookups are turned off for this library (`lookups_disabled`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You applied too often (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Matching is not set up (`metadata_unavailable`) */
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
	search_candidates: {
		parameters: {
			query?: {
				/** @description Words to search for instead of the work's title. */
				q?: string;
				/** @description An author to search for instead of the work's. */
				author?: string;
				/**
				 * @description An ISBN-10 or ISBN-13 (hyphens allowed) to look up first; the title and author search
				 *     runs when it finds nothing that fits.
				 */
				isbn?: string;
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
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['CandidateList'];
				};
			};
			/** @description A search text is too long (`invalid_request`) or the ISBN is not one (`invalid_isbn`) */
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
			/** @description No such work, or you may not identify books */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Online lookups are turned off for this library (`lookups_disabled`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You searched too often (`rate_limited`); see `Retry-After` */
			429: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Matching is not set up (`metadata_unavailable`) */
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
	list_work_clippings: {
		parameters: {
			query?: {
				/** @description Only this kind. */
				kind?: components['schemas']['ClippingKind'];
				/** @description Search the quotes and notes (case and accents do not matter). */
				q?: string;
				/** @description Page size, 1 to 500 (default 100). */
				limit?: number;
				/** @description How many to skip (default 0). */
				offset?: number;
				/** @description `newest` (default) or `book`. */
				sort?: components['schemas']['ClippingOrder'];
				/**
				 * @description A clipping id (from a link): answer with the page that has it (`offset` says where it
				 *     starts). `offset` is then used only if the filters leave the clipping out.
				 */
				clipping?: string;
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
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ClippingPage'];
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
	upload_cover: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'multipart/form-data': components['schemas']['CoverUpload'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['WorkDetail'];
				};
			};
			/** @description No `file` part, or the image is too large in pixels (`invalid_request`) */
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
			/** @description No such work */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description More than 8 MiB (`cover_too_large`) */
			413: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Not a JPEG, PNG, WebP or GIF image (`unsupported_image`) */
			415: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
		};
	};
	in_step: {
		parameters: {
			query?: {
				/** @description The ebook or audiobook being opened: only pairs with it are looked at. */
				item?: number;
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
			/** @description The map */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['InStep'];
				};
			};
			/** @description No map: the book has only one of the two formats, or they cannot be matched */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Unchanged (`If-None-Match`) */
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
			/** @description No such work or item */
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
	in_step_sentences: {
		parameters: {
			query?: {
				/** @description The ebook or audiobook being opened: only pairs with it are looked at. */
				item?: number;
				/** @description Only this chapter (index into the map's `chapters`); without it the whole book. */
				chapter?: number;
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
			/** @description The sentences */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['InStepSentences'];
				};
			};
			/** @description No alignment of sentences for this book */
			204: {
				headers: {
					[name: string]: unknown;
				};
				content?: never;
			};
			/** @description Unchanged (`If-None-Match`) */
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
			/** @description No such work or item */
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
	create_past_read_review: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['PastReadRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['PastReadResponse'];
				};
			};
			/** @description Bad rating, text or month, or a month without a year (`invalid_request`) */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description The book already has a finished or abandoned read (`read_exists`): write the review with `PUT /api/v1/works/{id}/review` */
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
	get_work_match: {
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
					'application/json': components['schemas']['WorkMatchInfo'];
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
			/** @description No such work, or you may not identify books */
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
	match_work: {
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
					'application/json': components['schemas']['MatchResponse'];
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
			/** @description No such work */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Online lookups are turned off for this library (`lookups_disabled`) */
			409: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Matching is not set up (`metadata_unavailable`) */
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
	mark_no_match: {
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
			/** @description Marked */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description No such work, or you may not identify books */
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
	list_work_reads: {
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
					'application/json': components['schemas']['ReadInfo'][];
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
	create_read: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['CreateReadRequest'];
			};
		};
		responses: {
			201: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReadInfo'];
				};
			};
			/** @description A date that is not `YYYY-MM-DD`, an end before the start, or dates the status cannot have */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
			/** @description You already have an open read of it (`open_read_exists`) */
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
	get_my_review: {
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
			/** @description Your review, or null if you have none */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReviewInfo'] | null;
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
	put_my_review: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
			};
			cookie?: never;
		};
		requestBody: {
			content: {
				'application/json': components['schemas']['ReviewRequest'];
			};
		};
		responses: {
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ReviewInfo'];
				};
			};
			/** @description Rating out of range, text too long, or neither a rating nor text */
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
			/** @description CSRF header missing (`csrf`) */
			403: {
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
	delete_my_review: {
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
			/** @description CSRF header missing (`csrf`) */
			403: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description You have no review of it */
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
	get_similar_books: {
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
					'application/json': components['schemas']['SimilarBooks'];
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
	get_similar_cover: {
		parameters: {
			query?: never;
			header?: never;
			path: {
				/** @description Work id */
				id: number;
				/** @description The provider's id from the work's similar books */
				book_id: number;
			};
			cookie?: never;
		};
		requestBody?: never;
		responses: {
			/** @description The image */
			200: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'image/*': components['schemas']['Binary'];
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
			/** @description No such work, or the book is not in its stored list, has no cover or it cannot be fetched (`no_cover`) */
			404: {
				headers: {
					[name: string]: unknown;
				};
				content: {
					'application/json': components['schemas']['ErrorBody'];
				};
			};
			/** @description Too many covers fetched (`rate_limited`); see `Retry-After` */
			429: {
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
