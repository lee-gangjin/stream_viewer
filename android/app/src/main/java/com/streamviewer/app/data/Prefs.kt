package com.streamviewer.app.data

import android.content.Context
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("stream_viewer_prefs", Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }

    var nidAut: String?
        get() = sp.getString("nid_aut", null)?.takeIf { it.isNotBlank() }
        set(value) = sp.edit().putString("nid_aut", value).apply()

    var nidSes: String?
        get() = sp.getString("nid_ses", null)?.takeIf { it.isNotBlank() }
        set(value) = sp.edit().putString("nid_ses", value).apply()

    fun cookieHeader(): String? {
        val aut = nidAut ?: return null
        val ses = nidSes ?: return null
        return "NID_AUT=$aut; NID_SES=$ses"
    }

    fun hasCookies(): Boolean = nidAut != null && nidSes != null

    fun clearCookies() {
        sp.edit().remove("nid_aut").remove("nid_ses").apply()
    }

    var preferredHeight: Int
        get() = sp.getInt("preferred_height", 0) // 0 = auto
        set(value) = sp.edit().putInt("preferred_height", value).apply()

    var useLlhls: Boolean
        get() = sp.getBoolean("use_llhls", true)
        set(value) = sp.edit().putBoolean("use_llhls", value).apply()

    var showChat: Boolean
        get() = sp.getBoolean("show_chat", true)
        set(value) = sp.edit().putBoolean("show_chat", value).apply()

    fun loadRecentSearches(): List<String> {
        val raw = sp.getString("recent_searches", null) ?: return emptyList()
        return runCatching { json.decodeFromString<List<String>>(raw) }.getOrDefault(emptyList())
    }

    fun addRecentSearch(query: String): List<String> {
        val q = query.trim()
        if (q.isEmpty()) return loadRecentSearches()
        val updated = (listOf(q) + loadRecentSearches().filterNot { it == q }).take(8)
        sp.edit().putString("recent_searches", json.encodeToString(updated)).apply()
        return updated
    }

    fun removeRecentSearch(query: String): List<String> {
        val updated = loadRecentSearches().filterNot { it == query }
        sp.edit().putString("recent_searches", json.encodeToString(updated)).apply()
        return updated
    }

    fun clearRecentSearches() {
        sp.edit().remove("recent_searches").apply()
    }
}
