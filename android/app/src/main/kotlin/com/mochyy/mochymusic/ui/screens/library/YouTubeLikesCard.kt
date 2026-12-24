package com.mochyy.mochymusic.ui.screens.library

import androidx.compose.ui.graphics.Color
import com.mochyy.mochymusic.db.entities.Playlist
import com.mochyy.mochymusic.db.entities.PlaylistEntity

internal val YouTubeLikesColors = listOf(Color(0xFFE53935), Color(0xFFC62828), Color(0xFFB71C1C), Color(0xFF8E1414))

internal fun List<Playlist>.withoutYouTubeLikes(): List<Playlist> = filterNot { it.id == PlaylistEntity.YOUTUBE_LIKES_PLAYLIST_ID }

internal fun List<Playlist>.youTubeLikes(): Playlist? = find { it.id == PlaylistEntity.YOUTUBE_LIKES_PLAYLIST_ID && it.songCount > 0 }
