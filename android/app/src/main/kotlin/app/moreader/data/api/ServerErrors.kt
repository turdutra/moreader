package app.moreader.data.api

import androidx.annotation.StringRes
import app.moreader.R

/**
 * Our sentence for a stable error code of the server (`common.serverError.*` of the message catalog, i18n/README.md),
 * or null: the server's own message (English) is then shown.
 */
@StringRes
fun serverErrorRes(code: String?): Int? =
    when (code) {
        "invalid_credentials" -> R.string.server_error_invalid_credentials
        "unauthorized" -> R.string.server_error_unauthorized
        "admin_required" -> R.string.server_error_admin_required
        "not_found" -> R.string.server_error_not_found
        "internal" -> R.string.server_error_internal
        "invalid_username" -> R.string.server_error_invalid_username
        "username_taken" -> R.string.server_error_username_taken
        "password_too_long" -> R.string.server_error_password_too_long
        "wrong_password" -> R.string.server_error_wrong_password
        "too_many_attempts" -> R.string.server_error_too_many_attempts
        "rate_limited" -> R.string.server_error_rate_limited
        "server_busy" -> R.string.server_error_server_busy
        "file_missing" -> R.string.server_error_file_missing
        "path_outside_library" -> R.string.server_error_path_outside_library
        "open_read_exists" -> R.string.server_error_open_read_exists
        "read_exists" -> R.string.server_error_read_exists
        "read_only" -> R.string.server_error_read_only
        "lookups_disabled" -> R.string.server_error_lookups_disabled
        "metadata_unavailable" -> R.string.server_error_metadata_unavailable
        "translate_disabled" -> R.string.server_error_translate_disabled
        "translator_unavailable" -> R.string.server_error_translator_unavailable
        "unsupported_format" -> R.string.server_error_unsupported_format
        "too_large" -> R.string.server_error_too_large
        "send_disabled" -> R.string.server_error_send_disabled
        "send_failed" -> R.string.server_error_send_failed
        "setup_complete" -> R.string.server_error_setup_complete
        else -> null
    }
