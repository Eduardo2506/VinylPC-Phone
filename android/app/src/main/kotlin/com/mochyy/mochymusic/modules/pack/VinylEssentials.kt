package com.mochyy.mochymusic.modules.pack

import com.mochyy.mochymusic.module.MochyModule
import com.mochyy.mochymusic.modules.ModuleOrigin
import com.mochyy.mochymusic.modules.youtube.YouTubeModule
import com.mochyy.mochymusic.pack.PackCapability
import com.vinyl.essentials.EssentialCanvas
import com.vinyl.essentials.EssentialCovers
import com.vinyl.essentials.EssentialInfo
import com.vinyl.essentials.EssentialLyrics
import com.vinyl.essentials.EssentialsVersion

internal object VinylEssentials {
    const val PackId = "vinyl-essentials"
    private const val Name = "Vinyl Essentials"

    val ProviderIds: List<String> = listOf(YouTubeModule.Id, EssentialLyrics.Id, EssentialCovers.Id, EssentialCanvas.Id, EssentialInfo.Id)

    val Origin = ModuleOrigin.Pack(
        packId = PackId,
        packName = Name,
        packSha256 = "",
        official = true,
        preinstalled = true,
    )

    val Info = InstalledPackInfo(
        packId = PackId,
        name = Name,
        version = EssentialsVersion,
        author = "Vinyl",
        description = "",
        packSha256 = "",
        signerSha256 = null,
        official = true,
        folder = "",
        fileName = "",
        capabilities = PackCapability.maskOf(
            listOf(
                PackCapability.CATALOG,
                PackCapability.LYRICS,
                PackCapability.METADATA,
                PackCapability.COVER,
                PackCapability.CANVAS,
                PackCapability.ARTIST_IMAGE,
            ),
        ),
        providerIds = ProviderIds,
        installedAt = 0L,
        iconPath = null,
        preinstalled = true,
    )

    fun modules(): List<MochyModule> = listOf(YouTubeModule(), EssentialLyrics(), EssentialCovers(), EssentialCanvas(), EssentialInfo())
}
