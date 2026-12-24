package com.mochyy.mochymusic.link.phone

import android.content.Context
import androidx.datastore.preferences.core.Preferences
import com.mochyy.mochymusic.BuildConfig
import com.mochyy.mochymusic.constants.AccountNameKey
import com.mochyy.mochymusic.constants.AuthUserKey
import com.mochyy.mochymusic.constants.DataSyncIdKey
import com.mochyy.mochymusic.constants.InnerTubeCookieKey
import com.mochyy.mochymusic.constants.LastFMSessionKey
import com.mochyy.mochymusic.constants.LastFMUsernameKey
import com.mochyy.mochymusic.constants.ListenBrainzTokenKey
import com.mochyy.mochymusic.constants.ListenBrainzUsernameKey
import com.mochyy.mochymusic.constants.PageIdKey
import com.mochyy.mochymusic.constants.VisitorDataKey
import com.mochyy.mochymusic.link.LinkAuth
import com.mochyy.mochymusic.module.catalog.extractBrandPageId
import com.mochyy.mochymusic.utils.dataStore
import kotlinx.coroutines.flow.first
import org.json.JSONObject

internal class AccountsToShare(val names: List<String>, val payload: JSONObject)

internal object AccountShare {
    suspend fun read(context: Context): AccountsToShare = gather(context.dataStore.data.first())

    suspend fun send(host: PhoneLinkHost, computer: LiveDevice, accounts: AccountsToShare): Boolean {
        val sealed = LinkAuth.seal(computer.key, accounts.payload.toString())
        return host.tell(computer, "/accounts", JSONObject().put("sealed", sealed))?.optJSONArray("taken") != null
    }

    private fun gather(prefs: Preferences): AccountsToShare {
        val names = mutableListOf<String>()
        val payload = JSONObject()
        fun add(site: String, name: String, user: String?, fields: Map<String, String?>) {
            payload.put(site, JSONObject(fields.filterValues { !it.isNullOrBlank() }))
            names += if (user.isNullOrBlank()) name else "$name ($user)"
        }
        val cookie = prefs[InnerTubeCookieKey]
        if (cookie != null && "SAPISID=" in cookie) {
            add(
                "youtube",
                "YouTube Music",
                prefs[AccountNameKey],
                mapOf(
                    "cookie" to cookie,
                    "visitor" to prefs[VisitorDataKey],
                    "page" to extractBrandPageId(prefs[PageIdKey], prefs[DataSyncIdKey]),
                    "index" to prefs[AuthUserKey],
                ),
            )
        }
        val listenBrainz = prefs[ListenBrainzTokenKey]
        if (!listenBrainz.isNullOrBlank()) {
            val user = prefs[ListenBrainzUsernameKey]
            add("listenbrainz", "ListenBrainz", user, mapOf("token" to listenBrainz, "user" to user))
        }
        val lastFm = prefs[LastFMSessionKey]
        if (!lastFm.isNullOrBlank() && BuildConfig.LASTFM_API_KEY.isNotBlank()) {
            val user = prefs[LastFMUsernameKey]
            add("lastfm", "Last.fm", user, mapOf("session" to lastFm, "user" to user, "key" to BuildConfig.LASTFM_API_KEY, "secret" to BuildConfig.LASTFM_SECRET))
        }
        return AccountsToShare(names, payload)
    }
}
