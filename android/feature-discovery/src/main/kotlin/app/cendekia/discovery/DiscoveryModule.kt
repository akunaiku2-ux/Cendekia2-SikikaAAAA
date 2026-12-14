package app.cendekia.discovery

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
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

/** Kerangka modul milik Agen 2 (PENEMUAN); pemiliknya mengisi isinya. */
class DiscoveryModule : FeatureModule {
    override val id = "discovery"
    override val primaryTab = PrimaryTab(
        route = "discovery/home",
        title = R.string.disc_tab_search,
        icon = Icons.Default.Search,
    )

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(primaryTab.route) { Placeholder() }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> = emptyList()

    override fun settingsSections(): List<SettingsSection> = emptyList()

    override fun registerTasks(tasks: BackgroundTasks) = Unit

    override fun services(): ServiceBundle = ServiceBundle()

    @Composable
    private fun Placeholder() = EmptyState(stringResource(R.string.disc_unavailable))
}
