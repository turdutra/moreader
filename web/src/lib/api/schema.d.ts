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
		ChangePasswordRequest: {
			current: string;
			/** @description At least 8 characters. */
			new: string;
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
		/** @description Liveness check, used by Docker/TrueNAS. */
		Health: {
			status: string;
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
		/**
		 * @description What a user may do.
		 * @enum {string}
		 */
		Role: 'admin' | 'user';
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
