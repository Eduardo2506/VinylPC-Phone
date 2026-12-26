package com.mochyy.mochymusic.ui.screens.settings.importsync

import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.navigation.NavController
import com.mochyy.mochymusic.importer.HandedLink
import com.mochyy.mochymusic.viewmodels.ImportSyncViewModel

sealed interface GivenList {
    data class Link(val text: String) : GivenList
    data class File(val uri: Uri) : GivenList
}

@Composable
fun GivenListOpener(
    given: GivenList?,
    onTaken: () -> Unit,
    navController: NavController,
    viewModel: ImportSyncViewModel = hiltViewModel(key = "given_list"),
) {
    LaunchedEffect(given) {
        when (given) {
            is GivenList.Link -> viewModel.loadLink(given.text)
            is GivenList.File -> viewModel.loadFile(given.uri, HandedLink.Label)
            null -> return@LaunchedEffect
        }
        onTaken()
    }
    PendingImportHost(viewModel = viewModel, navController = navController, given = true)
}
