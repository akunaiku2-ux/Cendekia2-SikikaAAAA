package app.cendekia.library

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.FeatureModule
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.contracts.PrimaryTab
import app.cendekia.contracts.SettingsSection
import app.cendekia.contracts.ServiceBundle
import app.cendekia.coreui.components.EmptyState

/** Kerangka modul milik Agen 3 (PUSTAKA); pemiliknya mengisi isinya. */
class LibraryModule : FeatureModule {
    override val id = "library"
    override val primaryTab = PrimaryTab(
        route = "library/home",
        title = R.string.lib_tab_library,
        icon = Icons.AutoMirrored.Filled.List,
    )

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(primaryTab.route) { Placeholder() }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> = emptyList()

    override fun settingsSections(): List<SettingsSection> = emptyList()

    override fun registerTasks(tasks: BackgroundTasks) = Unit

    override fun services(): ServiceBundle = ServiceBundle()

    @Composable
    private fun Placeholder() = EmptyState(stringResource(R.string.lib_unavailable))
}
