package com.filetransfersystem

import android.content.Context
import android.content.res.Configuration
import androidx.annotation.StringRes
import androidx.compose.runtime.staticCompositionLocalOf
import java.util.Locale

const val LANGUAGE_PREF_KEY = "app_language"

/** App-specific language independent of the system locale; English is the default. */
class AppStrings(context: Context, val language: String) {
    private val localizedContext: Context = context.createConfigurationContext(
        Configuration(context.resources.configuration).apply {
            setLocale(Locale.forLanguageTag(if (language == "vi") "vi" else "en"))
        }
    )

    fun get(@StringRes id: Int, vararg args: Any): String =
        localizedContext.resources.getString(id, *args)

    companion object {
        fun fromPreferences(context: Context): AppStrings {
            val language = context.getSharedPreferences("udp_transfer_prefs", Context.MODE_PRIVATE)
                .getString(LANGUAGE_PREF_KEY, "en")
            return AppStrings(context, if (language == "vi") "vi" else "en")
        }
    }
}

val LocalAppStrings = staticCompositionLocalOf<AppStrings> {
    error("AppStrings must be provided by MainActivity")
}

fun serviceErrorStringId(code: Int): Int = when (code) {
    -1 -> R.string.err_minus_1
    -2 -> R.string.err_minus_2
    -3 -> R.string.err_minus_3
    -4 -> R.string.err_minus_4
    -5 -> R.string.err_minus_5
    -6 -> R.string.err_minus_6
    -7 -> R.string.err_minus_7
    -97 -> R.string.err_minus_97
    -98 -> R.string.err_minus_98
    -99 -> R.string.err_minus_99
    else -> R.string.err_unknown
}

/** Derive presentation text from the persisted result code and transfer state.
 * Keeping this separate allows an instant language switch during a running upload.
 */
fun localizedUploadStatus(state: BackgroundUploadState, strings: AppStrings): String = when {
    state.running && state.fileName.isNotBlank() && state.fileHash.isNotBlank() ->
        strings.get(R.string.service_sending, state.fileName)
    state.running -> strings.get(R.string.service_preparing)
    state.resultCode == 0 -> strings.get(R.string.service_success)
    state.resultCode != null -> {
        val code = state.resultCode
        if (code in listOf(-1, -2, -3, -4, -5, -6, -7, -97, -98, -99))
            strings.get(serviceErrorStringId(code))
        else strings.get(R.string.err_unknown, code)
    }
    else -> strings.get(R.string.background_ready)
}
